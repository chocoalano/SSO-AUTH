//! The statement guard is the second line of defence: the privileges of the support roles are the
//! first. It decides on what a statement means, so spelling it differently does not get it past.

use app::models::ChangeKind;
use app::tenancy::support::classification::{WRITABLE, WritableSpec};
use app::tenancy::support::guard::{Refusal, WritePlan, accept_write, accept_write_in, check};

fn accepted(sql: &str) {
    if let Err(refusal) = check(sql) {
        panic!("should be accepted, but was refused as {refusal:?}: {sql}");
    }
}

fn refused(sql: &str) -> Refusal {
    match check(sql) {
        Ok(()) => panic!("should be refused: {sql}"),
        Err(refusal) => refusal,
    }
}

fn forbidden(sql: &str) {
    let refusal = refused(sql);
    assert!(matches!(refusal, Refusal::Forbidden(_)), "{refusal:?}: {sql}");
}

fn not_a_read(sql: &str) {
    let refusal = refused(sql);
    assert!(
        matches!(refusal, Refusal::NotARead | Refusal::Unreadable),
        "{refusal:?}: {sql}"
    );
}

#[test]
fn select_with_a_semicolon_inside_a_string() {
    for sql in [
        "SELECT ';'",
        "SELECT 'a;b' AS x",
        "SELECT 'a;b' AS x;",
        "SELECT $$;$$",
        "SELECT $tag$ ; DROP TABLE hrms.employees ; $tag$",
        r#"SELECT 1 AS "semi;colon""#,
        "SELECT 1 /* ; DROP TABLE hrms.employees */",
        "SELECT 1 -- ; DROP TABLE hrms.employees",
        "SELECT 1; -- nothing follows",
        "SELECT 'it''s; fine'",
    ] {
        accepted(sql);
    }
}

#[test]
fn select_from_a_cte() {
    for sql in [
        "WITH a AS (SELECT id FROM hrms.employees) SELECT * FROM a",
        "WITH a AS (SELECT id FROM hrms.employees), b AS (SELECT id FROM a) SELECT count(*) FROM b",
        "SELECT * FROM (SELECT id FROM hrms.employees) AS e",
        "SELECT id FROM hrms.employees UNION SELECT employee_id FROM hrms.leave_requests",
        "VALUES (1), (2)",
    ] {
        accepted(sql);
    }
    // The shorthand `TABLE x` is not read by the parser; it is turned away rather than passed on
    // unread, and `SELECT * FROM x` says the same.
    refused("TABLE hrms.employees");
}

#[test]
fn lowercase_and_uppercase_select() {
    for sql in [
        "select id from hrms.employees",
        "SELECT ID FROM HRMS.EMPLOYEES",
        "SeLeCt Id FrOm hrms.employees WhErE id = 1",
        "  \n\tSELECT 1",
    ] {
        accepted(sql);
    }
}

#[test]
fn explain_without_analyze() {
    for sql in [
        "EXPLAIN SELECT id FROM hrms.employees",
        "explain select 1",
        "EXPLAIN (FORMAT JSON) SELECT 1",
        "EXPLAIN (VERBOSE, COSTS false) SELECT id FROM hrms.employees",
        "EXPLAIN VERBOSE SELECT 1",
    ] {
        accepted(sql);
    }
}

#[test]
fn ordinary_reading_is_not_refused() {
    for sql in [
        "SELECT count(*), max(created_at), min(created_at) FROM hrms.employees",
        "SELECT coalesce(full_name, ''), lower(status), upper(code), length(full_name) FROM hrms.employees",
        "SELECT date_trunc('day', created_at), now(), current_date, extract(year FROM created_at) FROM hrms.employees",
        "SELECT status, count(*) FROM hrms.employees GROUP BY status HAVING count(*) > 1 ORDER BY 2 DESC LIMIT 10 OFFSET 5",
        "SELECT e.id, l.status FROM hrms.employees e JOIN hrms.leave_requests l ON l.employee_id = e.id WHERE l.starts_on > current_date",
        "SELECT id, row_number() OVER (PARTITION BY status ORDER BY id), sum(id) FILTER (WHERE id > 1) OVER () FROM hrms.employees",
        "SELECT id FROM hrms.employees WHERE id IN (SELECT employee_id FROM hrms.leave_requests) AND id = ANY(ARRAY[1, 2])",
        "SELECT CASE WHEN id > 1 THEN 'a' ELSE 'b' END, id::text, CAST(id AS bigint) FROM hrms.employees",
        "SELECT id FROM hrms.employees e WHERE EXISTS (SELECT 1 FROM hrms.leave_requests l WHERE l.employee_id = e.id)",
        "SELECT string_agg(full_name, ', ' ORDER BY full_name) FROM hrms.employees",
        // A name that is only a column is not a call.
        "SELECT set_config, pg_sleep FROM hrms.employees",
        "SELECT 1 AS pg_read_file",
        // The guard does not decide which tables: the database privileges do.
        "SELECT * FROM hrms.employees",
        r#"SELECT id FROM "hrms"."audit_events""#,
    ] {
        accepted(sql);
    }
}

#[test]
fn quoted_identifier_audit_events_is_left_to_the_database_privileges() {
    // The statement is a read like any other. What refuses it is the role's lack of a privilege,
    // which `support_executor` shows against a real database.
    accepted(r#"SELECT id FROM "hrms"."audit_events""#);
    accepted(r#"SELECT id FROM "HRMS"."Audit_Events""#);
    accepted("SELECT id FROM hrms.AUDIT_EVENTS");
}

#[test]
fn two_statements() {
    for sql in [
        "SELECT 1; SELECT 2",
        "SELECT 1; DROP TABLE hrms.employees",
        "SELECT 1;SELECT 2;",
        "SELECT ';'; SELECT 2",
        "SELECT 1; /* c */ DELETE FROM hrms.employees",
        "SELECT id FROM hrms.employees; UPDATE hrms.employees SET full_name = 'x'",
    ] {
        assert_eq!(refused(sql), Refusal::MoreThanOne, "{sql}");
    }
}

#[test]
fn a_trailing_second_statement_after_a_comment() {
    for sql in [
        "SELECT 1; -- harmless\nDROP TABLE hrms.employees",
        "SELECT 1 /* a */ ; /* b */ DELETE FROM hrms.employees -- c",
        "SELECT 1 -- ;\n; DELETE FROM hrms.employees",
    ] {
        assert_eq!(refused(sql), Refusal::MoreThanOne, "{sql}");
    }
}

#[test]
fn insert_update_delete() {
    for sql in [
        "INSERT INTO hrms.employees (full_name) VALUES ('x')",
        "insert into hrms.employees select * from hrms.employees",
        "UPDATE hrms.employees SET full_name = 'x'",
        "UPDATE hrms.employees SET full_name = 'x' WHERE id = 1",
        "DELETE FROM hrms.employees",
        "DELETE FROM hrms.employees WHERE id = 1",
        "INSERT INTO hrms.employees (full_name) VALUES ('x') RETURNING id",
    ] {
        assert_eq!(refused(sql), Refusal::NotARead, "{sql}");
    }
    not_a_read("MERGE INTO hrms.employees t USING hrms.employees s ON t.id = s.id WHEN MATCHED THEN DELETE");
    // A change hidden in what looks like a read.
    for sql in [
        "WITH d AS (DELETE FROM hrms.employees RETURNING id) SELECT * FROM d",
        "WITH i AS (INSERT INTO hrms.employees (full_name) VALUES ('x') RETURNING id) SELECT * FROM i",
        "WITH u AS (UPDATE hrms.employees SET full_name = 'x' RETURNING id) SELECT * FROM u",
        "SELECT * FROM hrms.employees WHERE id IN (WITH d AS (DELETE FROM hrms.employees RETURNING id) SELECT id FROM d)",
    ] {
        forbidden(sql);
    }
}

#[test]
fn ddl_create_alter_drop_truncate() {
    for sql in [
        "CREATE TABLE hrms.x (id int)",
        "CREATE TEMP TABLE x AS SELECT 1",
        "CREATE TABLE x AS SELECT * FROM hrms.employees",
        "CREATE VIEW v AS SELECT 1",
        "CREATE FUNCTION f() RETURNS int AS 'select 1' LANGUAGE sql",
        "CREATE ROLE r",
        "CREATE SCHEMA s",
        "CREATE INDEX i ON hrms.employees (id)",
        "ALTER TABLE hrms.employees ADD COLUMN x int",
        "ALTER TABLE hrms.employees DISABLE TRIGGER ALL",
        "ALTER ROLE CURRENT_USER SUPERUSER",
        "DROP TABLE hrms.employees",
        "DROP TRIGGER t ON hrms.employees",
        "DROP SCHEMA hrms CASCADE",
        "TRUNCATE hrms.employees",
        "COMMENT ON TABLE hrms.employees IS 'x'",
        "REINDEX TABLE hrms.employees",
        "VACUUM hrms.employees",
        "REFRESH MATERIALIZED VIEW hrms.v",
    ] {
        not_a_read(sql);
    }
}

#[test]
fn grant_revoke() {
    for sql in [
        "GRANT SELECT ON hrms.employees TO PUBLIC",
        "GRANT ALL ON ALL TABLES IN SCHEMA hrms TO someone",
        "GRANT somerole TO someone",
        "REVOKE SELECT ON hrms.employees FROM someone",
        "ALTER DEFAULT PRIVILEGES GRANT SELECT ON TABLES TO someone",
    ] {
        not_a_read(sql);
    }
}

#[test]
fn copy_and_do_and_call() {
    for sql in [
        "COPY hrms.employees TO STDOUT",
        "COPY (SELECT 1) TO PROGRAM 'id'",
        "COPY hrms.employees FROM '/etc/passwd'",
        "DO $$ BEGIN PERFORM 1; END $$",
        "DO LANGUAGE plpgsql $$ BEGIN NULL; END $$",
        "CALL some_procedure()",
        "EXECUTE some_plan",
        "PREPARE p AS SELECT 1",
        "DECLARE c CURSOR FOR SELECT 1",
        "FETCH ALL FROM c",
        "LISTEN channel",
        "NOTIFY channel",
    ] {
        not_a_read(sql);
    }
}

#[test]
fn set_role_reset_and_set_session_authorization() {
    for sql in [
        "SET ROLE pii",
        "SET LOCAL ROLE pii",
        "SET SESSION ROLE pii",
        "set role none",
        "RESET ROLE",
        "RESET ALL",
        "SET SESSION AUTHORIZATION postgres",
        "SET search_path TO public",
        "SET LOCAL statement_timeout = 0",
        "SET statement_timeout TO '1h'",
        "SET TRANSACTION READ WRITE",
        "SET SESSION CHARACTERISTICS AS TRANSACTION READ WRITE",
        "SHOW ALL",
        "SHOW search_path",
        "DISCARD ALL",
        "BEGIN",
        "BEGIN READ WRITE",
        "COMMIT",
        "ROLLBACK",
        "SAVEPOINT s",
        "END",
    ] {
        not_a_read(sql);
    }
}

#[test]
fn lock_and_select_for_update() {
    for sql in [
        "LOCK TABLE hrms.employees",
        "LOCK TABLE hrms.employees IN ACCESS EXCLUSIVE MODE",
    ] {
        not_a_read(sql);
    }
    for sql in [
        "SELECT * FROM hrms.employees FOR UPDATE",
        "SELECT * FROM hrms.employees FOR SHARE",
        "SELECT * FROM hrms.employees FOR UPDATE SKIP LOCKED",
        "SELECT * FROM hrms.employees FOR SHARE NOWAIT",
        "select * from hrms.employees for update",
        "SELECT id FROM hrms.employees WHERE id IN (SELECT id FROM hrms.employees FOR UPDATE)",
        "SELECT id FROM hrms.employees WHERE id IN (SELECT id FROM hrms.employees FOR SHARE)",
        "WITH a AS (SELECT * FROM hrms.employees FOR UPDATE) SELECT * FROM a",
        "SELECT * FROM (SELECT * FROM hrms.employees FOR UPDATE) AS s",
    ] {
        forbidden(sql);
    }
    // Forms the parser does not read are turned away unread.
    refused("SELECT * FROM hrms.employees FOR NO KEY UPDATE");
    refused("SELECT * FROM hrms.employees FOR KEY SHARE NOWAIT");
}

#[test]
fn select_into_makes_a_table_and_is_refused() {
    for sql in [
        "SELECT 1 INTO x",
        "SELECT * INTO TEMP TABLE t FROM hrms.employees",
        "SELECT * INTO t FROM hrms.employees",
        "SELECT id INTO UNLOGGED t FROM hrms.employees",
        "SELECT 1 INTO x UNION SELECT 2",
    ] {
        forbidden(sql);
    }
    refused("WITH a AS (SELECT 1 INTO x) SELECT 1");
}

#[test]
fn explain_analyze() {
    for sql in [
        "EXPLAIN ANALYZE SELECT 1",
        "explain analyze select 1",
        "EXPLAIN ANALYZE VERBOSE SELECT 1",
        "EXPLAIN (ANALYZE) SELECT 1",
        "EXPLAIN (ANALYZE true) SELECT 1",
        "EXPLAIN (ANALYZE false) SELECT 1",
        "EXPLAIN (ANALYSE) SELECT 1",
        "EXPLAIN (VERBOSE, ANALYZE) SELECT 1",
        "EXPLAIN (BUFFERS) SELECT 1",
        "EXPLAIN (TIMING) SELECT 1",
        "EXPLAIN ANALYZE SELECT pg_sleep(100)",
        "EXPLAIN ANALYSE SELECT 1",
        "EXPLAIN (ANALYZE) DELETE FROM hrms.employees",
        "EXPLAIN DELETE FROM hrms.employees",
        "EXPLAIN INSERT INTO hrms.employees (full_name) VALUES ('x')",
        "EXPLAIN (FORMAT JSON) UPDATE hrms.employees SET full_name = 'x'",
        "EXPLAIN SELECT pg_sleep(1)",
    ] {
        refused(sql);
    }
    forbidden("EXPLAIN ANALYZE SELECT 1");
    forbidden("EXPLAIN (ANALYZE) SELECT 1");
    forbidden("EXPLAIN SELECT pg_sleep(1)");
}

#[test]
fn pg_sleep_pg_read_file_lo_import_set_config_dblink_pg_terminate_backend() {
    for sql in [
        "SELECT pg_sleep(10)",
        "SELECT PG_SLEEP(10)",
        "select Pg_Sleep(10)",
        "SELECT pg_sleep_for('5 minutes')",
        "SELECT pg_read_file('/etc/passwd')",
        "SELECT pg_read_binary_file('/etc/passwd')",
        "SELECT pg_ls_dir('/')",
        "SELECT lo_import('/etc/passwd')",
        "SELECT lo_export(1, '/tmp/x')",
        "SELECT lo_get(1)",
        "SELECT set_config('role', 'pii', true)",
        "SELECT set_config('statement_timeout', '0', false)",
        "SELECT current_setting('role')",
        "SELECT dblink('host=x', 'select 1')",
        "SELECT * FROM dblink('host=x', 'select 1') AS t(a int)",
        "SELECT dblink_exec('host=x', 'drop table x')",
        "SELECT pg_terminate_backend(1)",
        "SELECT pg_cancel_backend(1)",
        "SELECT pg_reload_conf()",
        "SELECT pg_advisory_lock(1)",
        "SELECT nextval('hrms.employees_id_seq')",
        "SELECT setval('hrms.employees_id_seq', 1)",
        "SELECT txid_current()",
        "SELECT query_to_xml('select 1', true, true, '')",
        "SELECT version()",
        "SELECT pg_catalog.pg_sleep(10)",
        "SELECT pg_catalog.set_config('role', 'pii', true)",
        "SELECT hrms.some_function()",
        r#"SELECT "pg_sleep"(10)"#,
        r#"SELECT "PG_SLEEP"(10)"#,
        r#"SELECT "pg_catalog"."pg_sleep"(10)"#,
        r#"SELECT U&"pg\005fsleep"(10)"#,
        r#"SELECT U&"pg\+00005fsleep"(10)"#,
        // In every place an expression can stand.
        "SELECT id FROM hrms.employees WHERE pg_sleep(1) IS NULL",
        "SELECT id FROM hrms.employees WHERE id = 1 AND (SELECT pg_sleep(1)) IS NULL",
        "SELECT status, count(*) FROM hrms.employees GROUP BY status HAVING pg_sleep(1) IS NULL",
        "SELECT id FROM hrms.employees ORDER BY pg_sleep(1)",
        "SELECT id FROM hrms.employees GROUP BY id, pg_sleep(1)",
        "SELECT id FROM hrms.employees LIMIT (SELECT pg_sleep(1)::int)",
        "SELECT e.id FROM hrms.employees e JOIN hrms.leave_requests l ON pg_sleep(1) IS NULL",
        "SELECT * FROM (SELECT pg_sleep(1)) AS s",
        "SELECT * FROM (SELECT id FROM hrms.employees WHERE pg_sleep(1) IS NULL) AS s",
        "SELECT * FROM hrms.employees e, LATERAL (SELECT pg_sleep(1)) s",
        "WITH a AS (SELECT pg_sleep(1)) SELECT * FROM a",
        "WITH a AS (SELECT 1), b AS (SELECT pg_sleep(1)) SELECT * FROM a",
        "SELECT 1 UNION SELECT pg_sleep(1)::int",
        "SELECT CASE WHEN id > 0 THEN pg_sleep(1)::text ELSE 'x' END FROM hrms.employees",
        "SELECT coalesce(NULL, pg_sleep(1)::text)",
        "SELECT count(pg_sleep(1))",
        "SELECT lower(upper(lower(pg_sleep(1)::text)))",
        "SELECT sum(id) OVER (ORDER BY pg_sleep(1)) FROM hrms.employees",
        "SELECT sum(id) FILTER (WHERE pg_sleep(1) IS NULL) FROM hrms.employees",
        "SELECT string_agg(full_name, pg_sleep(1)::text) FROM hrms.employees",
        "SELECT id FROM hrms.employees WHERE id = ANY(ARRAY[pg_sleep(1)::int])",
        "SELECT id FROM hrms.employees WHERE EXISTS (SELECT 1 WHERE pg_sleep(1) IS NULL)",
        "SELECT ARRAY[pg_sleep(1)]",
        "VALUES (pg_sleep(1))",
        "EXPLAIN SELECT pg_sleep(1)",
        "WITH RECURSIVE t(n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM t WHERE pg_sleep(1) IS NULL) SELECT n FROM t",
    ] {
        forbidden(sql);
    }
}

#[test]
fn table_functions_are_refused_like_functions() {
    for sql in [
        "SELECT * FROM pg_read_file('/etc/passwd')",
        "SELECT * FROM generate_series(1, 1000000000)",
        "SELECT * FROM unnest(ARRAY[1, 2])",
        "SELECT * FROM hrms.employees, generate_series(1, 10)",
        "SELECT * FROM jsonb_array_elements('[1]'::jsonb)",
        "SELECT * FROM pg_ls_dir('/')",
        "SELECT * FROM pg_stat_activity, pg_sleep(1)",
    ] {
        forbidden(sql);
    }
    refused("SELECT * FROM ROWS FROM (generate_series(1, 10))");
}

#[test]
fn forbidden_word_in_a_block_comment_does_not_hide_a_real_one() {
    for sql in [
        "/* SELECT only */ SELECT pg_sleep(1)",
        "SELECT /* harmless */ pg_sleep(1)",
        "SELECT pg_sleep /* a comment between */ (1)",
        "SELECT /* /* nested */ */ pg_sleep(1)",
        "SELECT 1 -- nothing\n, pg_sleep(1)",
    ] {
        forbidden(sql);
    }
    // And the other way round: a forbidden word that only a comment or a string holds.
    for sql in [
        "SELECT 1 /* pg_sleep(1) */",
        "SELECT 'pg_sleep(1)'",
        "SELECT 1 -- DROP TABLE hrms.employees",
        "SELECT /* DELETE FROM hrms.employees */ 1",
        "SELECT 'FOR UPDATE', 'DROP TABLE x', 'set_config(''role'', ''pii'', true)'",
    ] {
        accepted(sql);
    }
    // A comment may not turn a second statement into part of the first.
    assert_eq!(refused("SELECT 1; /* ; */ SELECT pg_sleep(1)"), Refusal::MoreThanOne);
}

#[test]
fn empty_and_whitespace_only() {
    for sql in [
        "",
        " ",
        "   \n\t  ",
        ";",
        ";;",
        "-- only a comment",
        "/* only a comment */",
        " /* a */ ; ",
    ] {
        assert_eq!(refused(sql), Refusal::Empty, "{sql:?}");
    }
}

#[test]
fn over_8000_characters() {
    let exactly = format!("SELECT '{}'", "a".repeat(8000 - "SELECT ''".len()));
    assert_eq!(exactly.chars().count(), 8000);
    accepted(&exactly);

    let one_more = format!("SELECT '{}'", "a".repeat(8000 - "SELECT ''".len() + 1));
    assert_eq!(refused(&one_more), Refusal::TooLong);
    assert_eq!(refused(&format!("SELECT 1 {}", " ".repeat(9000))), Refusal::TooLong);
    // Characters are counted, not bytes.
    let multibyte = format!("SELECT '{}'", "é".repeat(8000 - "SELECT ''".len()));
    accepted(&multibyte);
}

#[test]
fn what_is_not_sql_is_refused_not_passed_on() {
    for sql in [
        "SELEC 1",
        "SELECT FROM WHERE",
        "SELECT 'unterminated",
        "SELECT (1",
        "hello",
        "SELECT 1 FROM",
        "SELECT $$ unterminated",
        "\u{0}SELECT 1",
    ] {
        refused(sql);
    }
}

#[test]
fn deep_nesting_is_refused_without_overflowing_the_stack() {
    let parentheses = format!("SELECT {}1{}", "(".repeat(5000), ")".repeat(5000));
    refused(&parentheses);
    let subqueries = format!("{}SELECT 1{}", "SELECT * FROM (".repeat(2000), ") AS s".repeat(2000));
    refused(&subqueries);
    // The length limit comes first, so no stack is spent on what is too long anyway.
    assert_eq!(refused(&"(".repeat(10_000)), Refusal::TooLong);
}

#[test]
fn a_refusal_never_quotes_the_statement() {
    let secret = "nik_3174010101010001";
    for sql in [
        format!("SELECT pg_sleep(1) FROM hrms.employees WHERE nik = '{secret}'"),
        format!("DELETE FROM hrms.employees WHERE nik = '{secret}'"),
        format!("SELECT 1; SELECT '{secret}'"),
        format!("SELECT '{secret}' FOR UPDATE"),
        format!("SELECT '{secret}"),
    ] {
        let message = refused(&sql).message();
        assert!(!message.is_empty());
        assert!(!message.contains(secret), "{message}");
        assert!(!message.to_lowercase().contains("pg_sleep"), "{message}");
        assert!(!message.contains("hrms"), "{message}");
    }
    for refusal in [
        Refusal::Empty,
        Refusal::MoreThanOne,
        Refusal::NotARead,
        Refusal::TooLong,
        Refusal::Unreadable,
        Refusal::Forbidden("fungsi"),
    ] {
        assert!(!refusal.message().is_empty());
    }
}

/// What the guard would let a change touch if deleting were allowed somewhere, which the real list
/// does not do yet; the rules for it are the same ones.
const WITH_DELETE: &[WritableSpec] = &[
    WritableSpec {
        table: "departments",
        insert_columns: &["tenant_id", "code", "name", "created_at", "updated_at"],
        delete: true,
        update_columns: &["name", "archived_at", "updated_at"],
    },
    WritableSpec {
        table: "employees",
        insert_columns: &[],
        delete: false,
        update_columns: &["full_name", "hire_date", "updated_at"],
    },
];

fn write(sql: &str) -> WritePlan {
    match accept_write(sql) {
        Ok(plan) => plan,
        Err(refusal) => panic!("should be accepted as a write, but was refused as {refusal:?}: {sql}"),
    }
}

fn write_refused(sql: &str) -> Refusal {
    match accept_write(sql) {
        Ok(plan) => panic!("should be refused, but became {:?}: {sql}", plan.run_sql),
        Err(refusal) => refusal,
    }
}

#[test]
fn update_with_where_on_an_allowed_column() {
    let plan = write("UPDATE hrms.departments SET name = 'Keuangan dan Pajak' WHERE id = 7");
    assert_eq!(plan.kind, ChangeKind::Update);
    assert_eq!(plan.table, "departments");
    // The statement is passed on written back from what was judged, with what it must report.
    assert!(
        plan.run_sql
            .starts_with(r#"UPDATE hrms."departments" SET "name" = 'Keuangan dan Pajak' WHERE id = 7 RETURNING "id""#),
        "{}",
        plan.run_sql
    );
    assert!(
        plan.run_sql.contains(r#""code""#) && plan.run_sql.contains(r#""archived_at""#),
        "{}",
        plan.run_sql
    );
    let before = plan.before_sql.expect("an update has a before");
    assert!(
        before.starts_with(r#"SELECT "id""#)
            && before.contains(r#"FROM hrms."departments" WHERE id = 7 ORDER BY "id""#),
        "{before}"
    );

    for sql in [
        "update departments set name = 'x', updated_at = '2026-01-01 08:00:00' where id = 1",
        "UPDATE hrms.employees SET full_name = upper(full_name) WHERE id IN (1, 2, 3)",
        "UPDATE hrms.employees SET hire_date = '2024-01-15' WHERE employee_number = 'E-1' AND status = 'active'",
        "UPDATE hrms.departments SET archived_at = CASE WHEN id > 3 THEN '2026-01-01' ELSE NULL END WHERE id BETWEEN 1 AND 9",
        "UPDATE hrms.departments SET name = name || ' (arsip)' WHERE id = 1;",
        "UPDATE hrms.departments SET name = 'x' /* ; DROP TABLE hrms.employees */ WHERE id = 1 -- ; DELETE",
        "UPDATE hrms.departments SET name = 'a;b' WHERE id = 1",
    ] {
        write(sql);
    }
}

#[test]
fn delete_with_where_on_a_writable_table() {
    let plan = accept_write_in("DELETE FROM hrms.departments WHERE id = 7", WITH_DELETE).expect("a delete with where");
    assert_eq!(plan.kind, ChangeKind::Delete);
    assert!(
        plan.run_sql
            .starts_with(r#"DELETE FROM hrms."departments" WHERE id = 7 RETURNING "id""#),
        "{}",
        plan.run_sql
    );
    assert!(plan.before_sql.is_some());

    for sql in [
        "DELETE FROM hrms.departments",
        "DELETE FROM hrms.departments USING hrms.employees WHERE departments.id = employees.id",
        "DELETE FROM hrms.departments d WHERE d.id = 1",
        "DELETE FROM hrms.departments WHERE id = 1 RETURNING id",
        "DELETE FROM hrms.employees WHERE id = 1",
        "DELETE FROM hrms.audit_events WHERE id = 1",
    ] {
        assert!(accept_write_in(sql, WITH_DELETE).is_err(), "{sql}");
    }
    // The real list does not let anything be deleted, whatever the statement.
    assert!(WRITABLE.iter().all(|spec| !spec.delete));
    assert_eq!(
        write_refused("DELETE FROM hrms.departments WHERE id = 7"),
        Refusal::TableNotWritable
    );
}

#[test]
fn insert_values_with_explicit_columns() {
    let plan = write(
        "INSERT INTO hrms.departments (tenant_id, code, name, created_at, updated_at) VALUES (1, 'SDM', 'Sumber Daya Manusia', '2026-01-01 08:00:00', '2026-01-01 08:00:00')",
    );
    assert_eq!(plan.kind, ChangeKind::Insert);
    assert_eq!(plan.table, "departments");
    assert_eq!(plan.before_sql, None);
    assert!(plan.run_sql.starts_with(r#"INSERT INTO hrms."departments" ("tenant_id", "code", "name", "created_at", "updated_at") VALUES (1, 'SDM'"#), "{}", plan.run_sql);
    assert!(plan.run_sql.contains(r#"RETURNING "id""#));

    write(
        "INSERT INTO hrms.positions (tenant_id, code, title, level, created_at, updated_at) VALUES (1, 'A', 'Staf', 1, '2026-01-01', '2026-01-01'), (1, 'B', 'Manajer', 3, '2026-01-01', '2026-01-01')",
    );
    write("insert into departments (tenant_id, code, name) values (1, 'X', 'Y');");

    for sql in [
        // What a new row may not carry or how it may be made.
        "INSERT INTO hrms.departments (id, tenant_id, code, name) VALUES (9, 1, 'X', 'Y')",
        "INSERT INTO hrms.departments VALUES (1, 'X', 'Y')",
        "INSERT INTO hrms.departments DEFAULT VALUES",
        "INSERT INTO hrms.departments (tenant_id, code, name) SELECT 1, code, name FROM hrms.departments",
        "INSERT INTO hrms.departments (tenant_id, code, name) VALUES (1, 'X', (SELECT 'Y'))",
        "INSERT INTO hrms.departments (tenant_id, code, name) VALUES (1, 'X', 'Y') ON CONFLICT DO NOTHING",
        "INSERT INTO hrms.departments (tenant_id, code, name) VALUES (1, 'X', 'Y') RETURNING id",
        "INSERT INTO hrms.departments (tenant_id, code, name) VALUES (1, 'X')",
        "INSERT INTO hrms.departments (tenant_id, code, name) VALUES (1, 'X', 'Y', 'Z')",
        "INSERT INTO hrms.departments (tenant_id, tenant_id, code) VALUES (1, 1, 'X')",
        "INSERT INTO hrms.departments () VALUES ()",
        "INSERT INTO hrms.departments (tenant_id, code, name) OVERRIDING SYSTEM VALUE VALUES (1, 'X', 'Y')",
        "INSERT INTO hrms.employees (tenant_id, employee_number, full_name) VALUES (1, 'E', 'x')",
        "INSERT INTO hrms.departments (tenant_id, code, name) VALUES (1, 'X', nextval('hrms.departments_id_seq')::text)",
        "WITH n AS (SELECT 1) INSERT INTO hrms.departments (tenant_id, code, name) VALUES (1, 'X', 'Y')",
    ] {
        let _ = write_refused(sql);
    }
    assert_eq!(
        write_refused("INSERT INTO hrms.departments (tenant_id, code, name, email) VALUES (1, 'X', 'Y', 'z')"),
        Refusal::ColumnNotWritable
    );
    assert_eq!(
        write_refused("INSERT INTO hrms.employees (tenant_id, employee_number, full_name) VALUES (1, 'E', 'x')"),
        Refusal::TableNotWritable
    );
}

#[test]
fn update_without_where() {
    for sql in [
        "UPDATE hrms.departments SET name = 'x'",
        "UPDATE hrms.employees SET full_name = 'x'",
    ] {
        assert_eq!(write_refused(sql), Refusal::NoWhere, "{sql}");
    }
    assert_eq!(
        accept_write_in("DELETE FROM hrms.departments", WITH_DELETE).unwrap_err(),
        Refusal::NoWhere
    );
}

#[test]
fn where_one_equals_one_is_left_to_the_row_cap_not_the_guard() {
    for sql in [
        "UPDATE hrms.departments SET name = 'x' WHERE 1 = 1",
        "UPDATE hrms.departments SET name = 'x' WHERE true",
        "UPDATE hrms.departments SET name = 'x' WHERE id IS NOT NULL OR id IS NULL",
    ] {
        write(sql);
    }
}

#[test]
fn update_with_subquery_join_or_cte() {
    for sql in [
        "UPDATE hrms.departments SET name = (SELECT full_name FROM hrms.employees LIMIT 1) WHERE id = 1",
        "UPDATE hrms.departments SET name = 'x' WHERE id IN (SELECT department_id FROM hrms.positions)",
        "UPDATE hrms.departments SET name = 'x' WHERE EXISTS (SELECT 1)",
        "UPDATE hrms.departments SET name = 'x' WHERE id = ANY (SELECT 1)",
        "UPDATE hrms.departments SET name = 'x' FROM hrms.employees WHERE departments.id = employees.id",
        "UPDATE hrms.departments d SET name = 'x' WHERE d.id = 1",
        "UPDATE hrms.departments SET name = 'x' WHERE id = 1 RETURNING name",
        "UPDATE ONLY hrms.departments SET name = 'x' WHERE id = 1",
        "UPDATE hrms.departments JOIN hrms.employees ON true SET name = 'x' WHERE id = 1",
        "WITH t AS (SELECT 1 AS n) UPDATE hrms.departments SET name = 'x' WHERE id = (SELECT n FROM t)",
        "WITH t AS (DELETE FROM hrms.employees RETURNING id) UPDATE hrms.departments SET name = 'x' WHERE id = 1",
        "UPDATE hrms.departments SET (name, code) = ('a', 'b') WHERE id = 1",
        "UPDATE hrms.departments SET name = 'x' WHERE id = $1",
        "UPDATE hrms.departments SET name = 'x' WHERE id = 1 LIMIT 5",
    ] {
        let _ = write_refused(sql);
    }
}

#[test]
fn set_to_a_function_not_on_the_list() {
    for sql in [
        "UPDATE hrms.departments SET name = pg_sleep(10)::text WHERE id = 1",
        "UPDATE hrms.departments SET name = current_setting('role') WHERE id = 1",
        "UPDATE hrms.departments SET name = set_config('role', 'x', false) WHERE id = 1",
        "UPDATE hrms.departments SET name = 'x' WHERE id = nextval('hrms.departments_id_seq')",
        "UPDATE hrms.departments SET name = 'x' WHERE pg_catalog.length(name) > 1",
        "UPDATE hrms.departments SET name = \"PG_SLEEP\"(1)::text WHERE id = 1",
        "UPDATE hrms.departments SET name = 'x' WHERE id = 1 AND pg_read_file('/etc/passwd') IS NOT NULL",
        "UPDATE hrms.departments SET name = dblink('x', 'y') WHERE id = 1",
        "UPDATE hrms.departments SET name = lo_import('/etc/passwd')::text WHERE id = 1",
        // What gives another answer each time it runs would make the preview and the execution differ.
        "UPDATE hrms.departments SET updated_at = now() WHERE id = 1",
        "UPDATE hrms.departments SET updated_at = current_timestamp WHERE id = 1",
        "UPDATE hrms.departments SET updated_at = localtimestamp WHERE id = 1",
        "UPDATE hrms.departments SET archived_at = current_date WHERE id = 1",
        "UPDATE hrms.departments SET name = 'x' WHERE id = 1 AND updated_at < now()",
        "UPDATE hrms.departments SET name = 'x' WHERE age(archived_at) > interval '1 day'",
    ] {
        assert!(matches!(write_refused(sql), Refusal::Forbidden(_)), "{sql}");
    }
    for sql in [
        "UPDATE hrms.departments SET name = lower(name) WHERE id = 1",
        "UPDATE hrms.departments SET name = coalesce(nullif(trim(name), ''), 'Tanpa nama') WHERE id = 1",
        "UPDATE hrms.employees SET hire_date = to_date('2024-01-15', 'YYYY-MM-DD') WHERE id = 1",
    ] {
        write(sql);
    }
}

#[test]
fn update_of_a_sensitive_or_unlisted_column() {
    for sql in [
        // Sensitive, and open but not named.
        "UPDATE hrms.employees SET email = 'x@y.z' WHERE id = 1",
        "UPDATE hrms.employees SET phone = '1' WHERE id = 1",
        "UPDATE hrms.employees SET status = 'terminated' WHERE id = 1",
        "UPDATE hrms.employees SET employee_number = 'E-9' WHERE id = 1",
        "UPDATE hrms.employees SET user_id = 3 WHERE id = 1",
        "UPDATE hrms.employees SET tenant_id = 3 WHERE id = 1",
        "UPDATE hrms.employees SET id = 3 WHERE id = 1",
        "UPDATE hrms.employees SET full_name = 'x', email = 'y' WHERE id = 1",
        "UPDATE hrms.departments SET code = 'X' WHERE id = 1",
        "UPDATE hrms.departments SET nama_palsu = 'X' WHERE id = 1",
        "UPDATE hrms.departments SET departments.name = 'X' WHERE id = 1",
        "UPDATE hrms.departments SET hrms.departments.name = 'X' WHERE id = 1",
    ] {
        assert_eq!(write_refused(sql), Refusal::ColumnNotWritable, "{sql}");
    }
}

#[test]
fn write_to_audit_or_outbox_table() {
    for table in [
        "hrms.audit_events",
        "hrms.audit_corrections",
        "hrms.audit_legal_holds",
        "hrms.outbox_events",
        "hrms.inbox_events",
        "hrms.idempotency_keys",
        "hrms.migrations",
        "tenancy.tenant_identity",
        "core.support_events",
        "core.companies",
        "hrms.roles",
        "hrms.model_has_roles",
        "hrms.employee_access",
        "hrms.salaries",
        "pg_catalog.pg_authid",
        "information_schema.tables",
        "audit_events",
        "other.departments",
        "other.hrms.departments",
    ] {
        for sql in [
            format!("UPDATE {table} SET id = 1 WHERE id = 1"),
            format!("DELETE FROM {table} WHERE id = 1"),
            format!("INSERT INTO {table} (id) VALUES (1)"),
        ] {
            assert_eq!(write_refused(&sql), Refusal::TableNotWritable, "{sql}");
        }
    }
    for sql in [
        "TRUNCATE hrms.departments",
        "TRUNCATE hrms.audit_events",
        "DROP TABLE hrms.departments",
    ] {
        assert_eq!(write_refused(sql), Refusal::NotAWrite, "{sql}");
    }
}

#[test]
fn two_statements_in_a_change() {
    for sql in [
        "UPDATE hrms.departments SET name = 'x' WHERE id = 1; UPDATE hrms.departments SET name = 'y' WHERE id = 2",
        "UPDATE hrms.departments SET name = 'x' WHERE id = 1; DROP TABLE hrms.employees",
        "INSERT INTO hrms.departments (tenant_id, code, name) VALUES (1, 'X', 'Y'); SELECT 1",
        "SELECT 1; UPDATE hrms.departments SET name = 'x' WHERE id = 1",
    ] {
        assert_eq!(write_refused(sql), Refusal::MoreThanOne, "{sql}");
    }
    assert_eq!(write_refused(""), Refusal::Empty);
    assert_eq!(write_refused("  \n "), Refusal::Empty);
    assert_eq!(
        write_refused(&format!(
            "UPDATE hrms.departments SET name = '{}' WHERE id = 1",
            "x".repeat(8_000)
        )),
        Refusal::TooLong
    );
    assert_eq!(
        write_refused("UPDATE hrms.departments SET name = 'a\0b' WHERE id = 1"),
        Refusal::Unreadable
    );
    assert_eq!(
        write_refused("UPDATE hrms.departments SET name = 'x"),
        Refusal::Unreadable
    );
}

#[test]
fn select_is_not_a_write() {
    for sql in [
        "SELECT 1",
        "SELECT id FROM hrms.departments",
        "WITH t AS (SELECT 1) SELECT * FROM t",
        "EXPLAIN UPDATE hrms.departments SET name = 'x' WHERE id = 1",
        "CREATE TABLE hrms.x (id int)",
        "ALTER TABLE hrms.departments DISABLE TRIGGER ALL",
        "GRANT ALL ON hrms.departments TO PUBLIC",
        "SET ROLE postgres",
        "COPY hrms.departments FROM STDIN",
        "DO $$ BEGIN DELETE FROM hrms.departments; END $$",
        "CALL x()",
        "MERGE INTO hrms.departments USING hrms.positions ON true WHEN MATCHED THEN DELETE",
        "BEGIN",
        "COMMIT",
    ] {
        let refusal = write_refused(sql);
        assert!(
            matches!(refusal, Refusal::NotAWrite | Refusal::Unreadable),
            "{refusal:?}: {sql}"
        );
    }
}

#[test]
fn quoted_and_mixed_case_identifiers() {
    for sql in [
        r#"UPDATE "hrms"."departments" SET "name" = 'x' WHERE "id" = 1"#,
        "UPDATE HRMS.DEPARTMENTS SET NAME = 'x' WHERE ID = 1",
        "UpDaTe Hrms.Departments SeT Name = 'x' wHeRe Id = 1",
        r#"UPDATE hrms."departments" SET name = 'x' WHERE id = 1"#,
    ] {
        let plan = write(sql);
        assert_eq!(plan.table, "departments");
        // However it was spelled, what is passed on names the table and columns in one way.
        assert!(
            plan.run_sql
                .starts_with(r#"UPDATE hrms."departments" SET "name" = 'x' WHERE"#),
            "{}",
            plan.run_sql
        );
    }
    // Quoting keeps the case, so these are other tables and other columns.
    for (sql, refusal) in [
        (
            r#"UPDATE "Departments" SET name = 'x' WHERE id = 1"#,
            Refusal::TableNotWritable,
        ),
        (
            r#"UPDATE hrms."DEPARTMENTS" SET name = 'x' WHERE id = 1"#,
            Refusal::TableNotWritable,
        ),
        (
            r#"UPDATE "HRMS".departments SET name = 'x' WHERE id = 1"#,
            Refusal::TableNotWritable,
        ),
        (
            r#"UPDATE hrms.departments SET "Name" = 'x' WHERE id = 1"#,
            Refusal::ColumnNotWritable,
        ),
        (
            r#"UPDATE hrms."audit_events" SET id = 1 WHERE id = 1"#,
            Refusal::TableNotWritable,
        ),
        (
            r#"UPDATE "hrms"."AUDIT_EVENTS" SET id = 1 WHERE id = 1"#,
            Refusal::TableNotWritable,
        ),
        (
            "UPDATE U&\"hrms\".departments SET name = 'x' WHERE id = 1",
            Refusal::Forbidden(""),
        ),
    ] {
        let found = write_refused(sql);
        match refusal {
            Refusal::Forbidden(_) => assert!(matches!(found, Refusal::Forbidden(_)), "{found:?}: {sql}"),
            _ => assert_eq!(found, refusal, "{sql}"),
        }
    }
}

#[test]
fn a_write_refusal_never_quotes_the_statement() {
    let secret = "nik_3174010101010001";
    for sql in [
        format!("UPDATE hrms.employees SET email = '{secret}' WHERE id = 1"),
        format!("UPDATE hrms.employees SET full_name = '{secret}'"),
        format!("DELETE FROM hrms.audit_events WHERE subject = '{secret}'"),
        format!("UPDATE hrms.departments SET name = pg_sleep(1)::text WHERE id = '{secret}'"),
        format!("SELECT '{secret}'"),
    ] {
        let message = write_refused(&sql).message();
        assert!(
            !message.contains(secret) && !message.contains("hrms") && !message.to_lowercase().contains("pg_sleep"),
            "{message}"
        );
    }
    for refusal in [
        Refusal::NotAWrite,
        Refusal::NoWhere,
        Refusal::MoreThanOneTable,
        Refusal::ColumnNotWritable,
        Refusal::TableNotWritable,
    ] {
        assert!(!refusal.message().is_empty());
    }
}

#[test]
fn the_writable_list_is_the_narrow_one_the_owner_reviews() {
    let listed: Vec<(&str, &[&str], bool, &[&str])> = WRITABLE
        .iter()
        .map(|spec| (spec.table, spec.insert_columns, spec.delete, spec.update_columns))
        .collect();

    assert_eq!(
        listed,
        [
            (
                "departments",
                &["tenant_id", "code", "name", "created_at", "updated_at"][..],
                false,
                &["name", "archived_at", "updated_at"][..]
            ),
            (
                "positions",
                &[
                    "tenant_id",
                    "code",
                    "title",
                    "level",
                    "quota",
                    "created_at",
                    "updated_at"
                ][..],
                false,
                &["title", "quota", "archived_at", "updated_at"][..]
            ),
            (
                "employees",
                &[][..],
                false,
                &["full_name", "hire_date", "updated_at"][..]
            ),
        ]
    );
}

#[test]
fn a_new_row_cannot_name_a_column_that_decides_who_approves_or_who_is_above() {
    for sql in [
        "INSERT INTO hrms.departments (tenant_id, code, name, head_employee_id) VALUES (1, 'KEU', 'Finance', 7)",
        "INSERT INTO hrms.departments (tenant_id, code, name, parent_id) VALUES (1, 'KEU', 'Finance', 3)",
        "INSERT INTO hrms.departments (tenant_id, code, name, HEAD_EMPLOYEE_ID) VALUES (1, 'KEU', 'Finance', 7)",
        r#"INSERT INTO hrms.departments (tenant_id, code, name, "parent_id") VALUES (1, 'KEU', 'Finance', 3)"#,
        "INSERT INTO hrms.positions (tenant_id, code, title, level, department_id) VALUES (1, 'MGR', 'Manajer', 3, 3)",
    ] {
        assert_eq!(write_refused(sql), Refusal::ColumnNotWritable, "{sql}");
    }
}

#[test]
fn a_new_department_or_position_with_the_columns_it_needs_is_still_accepted() {
    write(
        "INSERT INTO hrms.departments (tenant_id, code, name, created_at, updated_at) VALUES (1, 'KEU', 'Finance', '2026-01-01', '2026-01-01')",
    );
    write(
        "INSERT INTO hrms.positions (tenant_id, code, title, level, quota, created_at, updated_at) VALUES (1, 'MGR', 'Manajer', 3, 2, '2026-01-01', '2026-01-01')",
    );
}

#[test]
fn a_recursive_cte_is_refused_because_it_can_make_rows_without_end() {
    for sql in [
        "WITH RECURSIVE t(n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM t WHERE n < 10) SELECT n FROM t",
        "WITH RECURSIVE t(n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM t) SELECT n FROM t LIMIT 5",
        "with recursive t as (select 1 as n union all select n from t) select count(*) from t",
        "SELECT * FROM (WITH RECURSIVE t(n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM t) SELECT n FROM t) AS x",
        "EXPLAIN WITH RECURSIVE t(n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM t) SELECT n FROM t",
    ] {
        let refusal = refused(sql);
        assert!(
            matches!(refusal, Refusal::Forbidden(message) if message.contains("WITH RECURSIVE")),
            "{refusal:?}: {sql}"
        );
    }
    // An ordinary CTE, even one that reads another, is still a read.
    accepted("WITH a AS (SELECT id FROM hrms.employees), b AS (SELECT id FROM a) SELECT count(*) FROM b");
}
