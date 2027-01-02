//! What PostgreSQL itself lets support staff do in a tenant's database. These run against a real
//! server, with the real HRMS migrations, because privileges are the only boundary that counts:
//! a statement guard is a second line, never the first.

use app::actions::tenants;
use app::config::tenancy::Tenancy;
use app::models::{Tenant, User};
use app::tenancy::migrator::TenantMigrations;
use app::tenancy::{self, provisioner, support};
use laravel::config::database::ConnectionConfig;
use laravel::db::sqlx::AssertSqlSafe;
use laravel::db::{self, AnyConnection};
use laravel::testing::prelude::*;
use url::Url;

fn app_with_hrms() -> Application {
    app::testing::configure()
        .with_services(|app| {
            app.instance(TenantMigrations::bundled());
        })
        .create()
}

fn settings() -> Tenancy {
    laravel::config().section::<Tenancy>().clone()
}

fn hex(tenant: &Tenant) -> String {
    tenant.public_id.to_string().replace('-', "")
}

/// The tenant's support role: `ro`, `pii` or `rw`.
fn support_role(tenant: &Tenant, mode: &str) -> String {
    format!("{}_t{}_support_{mode}", settings().prefix, hex(tenant))
}

fn runtime_role(tenant: &Tenant, capability: &str) -> String {
    format!("{}_t{}_{capability}", settings().prefix, hex(tenant))
}

/// The login that signs in for sessions of one mode: `ro`, `pii` or `rw`.
fn login(mode: &str) -> String {
    app::testing::support_login(&settings().prefix, mode)
}

/// What the first design called the one login for every mode.
fn legacy_executor() -> String {
    format!("{}_support_executor", settings().prefix)
}

const MODES: [&str; 3] = ["ro", "pii", "rw"];

fn database(tenant: &Tenant) -> String {
    tenant.database_name.clone().unwrap()
}

fn central_database() -> String {
    let url = settings().database_url.unwrap();

    Url::parse(&url).unwrap().path().trim_start_matches('/').to_owned()
}

async fn tenant_with_hrms(slug: &str) -> laravel::Result<Tenant> {
    let user = User::factory().create().await?;
    let tenant = tenants::create(&user, slug, slug).await?;
    tenants::activate(&tenant, "hrms").await?;

    Tenant::find_or_fail(tenant.id).await
}

/// The login of `mode`, signed in to a database of the caller's choosing, and acting as `role`
/// when one is named.
fn executor_in(database: &str, mode: &str, role: Option<&str>) -> laravel::Result<AnyConnection> {
    let settings = settings();
    let url = settings.login_url(mode).expect("the tests give each login an address");
    let mut url = Url::parse(url)?;
    url.set_path(database);
    let mut config = ConnectionConfig::new(url.as_str())
        .max_connections(1)
        .acquire_timeout(5.seconds());
    if let Some(role) = role {
        config = config.initialize(AssertSqlSafe(format!(r#"SET ROLE "{role}""#)));
    }

    db::manager().connect(config)
}

/// A support session as the database sees it: the login of `mode`, acting as the tenant's role for it.
fn session(tenant: &Tenant, mode: &str) -> laravel::Result<AnyConnection> {
    executor_in(&database(tenant), mode, Some(&support_role(tenant, mode)))
}

fn inside(tenant: &Tenant) -> laravel::Result<AnyConnection> {
    tenancy::admin(Some(&database(tenant)))
}

async fn run(connection: &AnyConnection, sql: impl Into<String>) -> laravel::Result<()> {
    connection.query(AssertSqlSafe(sql.into())).unprepared().await?;

    Ok(())
}

async fn text(connection: &AnyConnection, sql: impl Into<String>) -> laravel::Result<String> {
    let value: Option<String> = connection.query(AssertSqlSafe(sql.into())).scalar().await?;

    Ok(value.unwrap_or_default())
}

/// Asserts the database turned the statement down for lack of privilege, which includes an object
/// that only its owner may change.
async fn denied(connection: &AnyConnection, sql: &str) {
    let error = run(connection, sql)
        .await
        .expect_err(&format!("the database allowed: {sql}"))
        .to_string();
    assert!(
        error.contains("permission denied") || error.contains("must be owner"),
        "`{sql}` failed, but not for privilege: {error}"
    );
}

async fn allowed(connection: &AnyConnection, sql: &str) {
    if let Err(error) = run(connection, sql).await {
        panic!("`{sql}` should work: {error}");
    }
}

#[laravel::test(app = app_with_hrms)]
async fn support_ro_cannot_select_a_sensitive_column(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    let ro = session(&tenant, "ro")?;

    allowed(
        &ro,
        "SELECT id, tenant_id, employee_number, full_name, status FROM hrms.employees",
    )
    .await;
    allowed(
        &ro,
        "SELECT id, employee_id, leave_type_id, starts_on, ends_on, status FROM hrms.leave_requests",
    )
    .await;
    for sql in [
        "SELECT email FROM hrms.employees",
        "SELECT phone, address, birth_date FROM hrms.employees",
        "SELECT * FROM hrms.employees",
        "SELECT employees.* FROM hrms.employees",
        "SELECT count(email) FROM hrms.employees",
        "SELECT id FROM hrms.employees WHERE email IS NOT NULL",
        "SELECT id FROM hrms.employees ORDER BY phone",
        "SELECT (hrms.employees.*)::text FROM hrms.employees",
        "SELECT reason FROM hrms.leave_requests",
        "SELECT basic FROM hrms.salaries",
        "SELECT nik_index FROM hrms.employee_identities",
        "SELECT cv_path FROM hrms.ats_candidates",
        "SELECT latitude FROM hrms.punches",
    ] {
        denied(&ro, sql).await;
    }

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn support_ro_cannot_select_a_table_that_is_not_classified(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    let owner = format!("{}_t{}_owner", settings().prefix, hex(&tenant));
    let building = tenancy::schema_owner(&database(&tenant), &owner, "hrms")?;
    // What HRMS might add in a later release, before anyone has decided about it.
    run(&building, "CREATE TABLE hrms.baru (id bigint, catatan text)").await?;
    run(&building, "ALTER TABLE hrms.employees ADD COLUMN npwp text").await?;
    run(
        &building,
        "CREATE VIEW hrms.pandangan AS SELECT id, email FROM hrms.employees",
    )
    .await?;
    support::provision(&tenant).await?;

    for mode in ["ro", "pii", "rw"] {
        let connection = session(&tenant, mode)?;
        for sql in [
            "SELECT id FROM hrms.baru",
            "SELECT * FROM hrms.baru",
            "SELECT npwp FROM hrms.employees",
            "SELECT id FROM hrms.pandangan",
            "SELECT id FROM hrms.migrations",
        ] {
            denied(&connection, sql).await;
        }
    }
    allowed(&session(&tenant, "ro")?, "SELECT id, full_name FROM hrms.employees").await;

    // A privilege somebody gave by hand, which the classification does not name, is taken back.
    let ro = support_role(&tenant, "ro");
    run(
        &inside(&tenant)?,
        format!(r#"GRANT SELECT (email) ON hrms.employees TO "{ro}""#),
    )
    .await?;
    allowed(&session(&tenant, "ro")?, "SELECT email FROM hrms.employees").await;
    support::provision(&tenant).await?;
    denied(&session(&tenant, "ro")?, "SELECT email FROM hrms.employees").await;

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn support_pii_can_select_a_sensitive_column(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    let pii = session(&tenant, "pii")?;

    allowed(
        &pii,
        "SELECT id, full_name, email, phone, address, birth_date FROM hrms.employees",
    )
    .await;
    allowed(&pii, "SELECT employee_id, basic, grade FROM hrms.salaries").await;
    allowed(&pii, "SELECT reason, attachment_name FROM hrms.leave_requests").await;
    allowed(&pii, "SELECT full_name, email FROM hrms.ats_candidates").await;
    // Not even a reason opens what nobody reads.
    for sql in [
        "SELECT id FROM hrms.audit_events",
        "SELECT * FROM hrms.audit_corrections",
        "SELECT id FROM hrms.face_references",
        "SELECT reference FROM hrms.face_references",
        "SELECT answers FROM hrms.performance_anonymous_responses",
        "SELECT body FROM hrms.performance_private_notes",
        "SELECT secret FROM hrms.attendance_machines",
        "SELECT sealed_secret FROM hrms.integration_subscriptions",
    ] {
        denied(&pii, sql).await;
    }

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn no_support_role_can_change_what_writable_does_not_name(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    let server = inside(&tenant)?;

    for mode in ["ro", "pii", "rw"] {
        let connection = session(&tenant, mode)?;
        for sql in [
            "INSERT INTO hrms.employees (tenant_id, employee_number, full_name, status, created_at, updated_at) VALUES (1, 'X', 'X', 'active', now(), now())",
            "UPDATE hrms.employees SET status = 'x'",
            "DELETE FROM hrms.employees",
            "TRUNCATE hrms.employees",
            "INSERT INTO hrms.audit_events (tenant_id) VALUES (1)",
            "UPDATE hrms.leave_requests SET status = 'approved'",
            "INSERT INTO core.companies (code, name, created_at, updated_at) VALUES ('X', 'X', now(), now())",
            "DELETE FROM core.support_events",
            "INSERT INTO core.support_events (session_id, kind) VALUES ('1', 'opened')",
            "CREATE TABLE hrms.percobaan (id int)",
            "CREATE TABLE core.percobaan (id int)",
            "CREATE TABLE public.percobaan (id int)",
            "CREATE SCHEMA percobaan",
            "ALTER TABLE hrms.employees DISABLE TRIGGER ALL",
            "DROP TABLE hrms.employees",
            "DROP TRIGGER audit_events_append_only ON hrms.audit_events",
            "SELECT id FROM core.companies",
            "SELECT * FROM tenancy.tenant_identity",
        ] {
            denied(&connection, sql).await;
        }

        // What rw may write is `WRITABLE` and nothing else; the tests below look at that.
        if mode == "rw" {
            continue;
        }
        let role = support_role(&tenant, mode);
        for (what, query) in [
            (
                "write to a table or column",
                "SELECT count(*) FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
                 WHERE n.nspname NOT IN ('pg_catalog', 'information_schema', 'pg_toast')
                 AND CASE WHEN c.relkind IN ('r', 'p', 'v', 'm', 'f')
                          THEN has_any_column_privilege($1::name, c.oid, 'INSERT, UPDATE, REFERENCES')
                               OR has_table_privilege($1::name, c.oid, 'DELETE, TRUNCATE, TRIGGER')
                          ELSE false END",
            ),
            (
                "use a sequence",
                "SELECT count(*) FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
                 WHERE n.nspname NOT IN ('pg_catalog', 'information_schema', 'pg_toast')
                 AND CASE WHEN c.relkind = 'S' THEN has_sequence_privilege($1::name, c.oid, 'USAGE, UPDATE') ELSE false END",
            ),
            (
                "create in a schema",
                "SELECT count(*) FROM pg_namespace WHERE has_schema_privilege($1::name, oid, 'CREATE')",
            ),
            (
                "create a temporary table",
                "SELECT count(*) WHERE has_database_privilege($1::name, current_database(), 'CREATE, TEMPORARY')",
            ),
        ] {
            let count: Option<i64> = server.query(query).bind(role.clone()).scalar().await?;
            assert_eq!(count, Some(0), "{role} can {what}");
        }
    }

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn support_roles_cannot_read_audit_tables(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    let server = inside(&tenant)?;

    for mode in ["ro", "pii", "rw"] {
        let connection = session(&tenant, mode)?;
        for table in [
            "audit_events",
            "audit_corrections",
            "audit_legal_holds",
            "outbox_events",
            "idempotency_keys",
            "migrations",
        ] {
            denied(&connection, &format!("SELECT * FROM hrms.{table}")).await;
            denied(&connection, &format!(r#"SELECT count(*) FROM "hrms"."{table}""#)).await;
            let reads: Option<i64> = server
                .query(AssertSqlSafe(format!(
                    "SELECT count(*) FROM pg_attribute WHERE attrelid = 'hrms.{table}'::regclass AND attnum > 0
                     AND has_column_privilege('{}', attrelid, attnum, 'SELECT')",
                    support_role(&tenant, mode)
                )))
                .scalar()
                .await?;
            assert_eq!(reads, Some(0), "{mode} reads a column of {table}");
        }
        denied(&connection, "SELECT id FROM hrms.AUDIT_EVENTS").await;
        denied(&connection, r#"SELECT id FROM "hrms"."audit_events""#).await;
    }

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn support_events_are_append_only_and_only_the_function_can_write_them(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    let server = inside(&tenant)?;

    for mode in ["ro", "pii", "rw"] {
        allowed(
            &session(&tenant, mode)?,
            "SELECT core.record_support_event('42', 'opened', 'sesi dibuka')",
        )
        .await;
    }
    let kept = text(
        &server,
        "SELECT string_agg(recorded_by || ':' || kind || ':' || session_id || ':' || detail, ',' ORDER BY id)
         FROM core.support_events",
    )
    .await?;
    // Who signed in is recorded, not who the caller says it is.
    assert_eq!(
        kept,
        format!(
            "{}:opened:42:sesi dibuka,{}:opened:42:sesi dibuka,{}:opened:42:sesi dibuka",
            login("ro"),
            login("pii"),
            login("rw")
        )
    );

    for mode in ["ro", "pii", "rw"] {
        let connection = session(&tenant, mode)?;
        for sql in [
            "INSERT INTO core.support_events (session_id, kind) VALUES ('1', 'opened')",
            "UPDATE core.support_events SET detail = 'diubah'",
            "DELETE FROM core.support_events",
            "TRUNCATE core.support_events",
            "SELECT * FROM core.support_events",
        ] {
            denied(&connection, sql).await;
        }
    }

    // Not even the table's owner can change what was written.
    let owner = format!("{}_t{}_owner", settings().prefix, hex(&tenant));
    let owning = tenancy::schema_owner(&database(&tenant), &owner, "core")?;
    for sql in [
        "UPDATE support_events SET detail = 'diubah'",
        "DELETE FROM support_events",
        "TRUNCATE support_events",
    ] {
        let error = run(&owning, sql).await.expect_err(sql).to_string();
        assert!(error.contains("append-only"), "{sql}: {error}");
    }
    let bad_kind = run(&server, "SELECT core.record_support_event('1', 'dihapus', 'x')").await;
    assert!(bad_kind.is_err(), "an event of a kind nothing writes");
    let no_session = run(&server, "SELECT core.record_support_event('', 'opened', 'x')").await;
    assert!(no_session.is_err(), "an event of no session");

    // Neither the application's runtime roles nor everyone else reach the table or the function.
    for capability in ["core", "hrms"] {
        let connection = tenancy::unpooled(&tenant, capability).await?;
        for sql in [
            "SELECT core.record_support_event('1', 'opened', 'x')",
            "SELECT * FROM core.support_events",
            "INSERT INTO core.support_events (session_id, kind) VALUES ('1', 'opened')",
            "UPDATE core.support_events SET detail = 'x'",
        ] {
            denied(&connection, sql).await;
        }
    }
    let executable = text(
        &server,
        "SELECT string_agg(pg_get_userbyid(acl.grantee), ',' ORDER BY pg_get_userbyid(acl.grantee))
         FROM pg_proc, aclexplode(proacl) AS acl WHERE proname = 'record_support_event'",
    )
    .await?;
    let owner_and_roles = [
        owner,
        support_role(&tenant, "pii"),
        support_role(&tenant, "ro"),
        support_role(&tenant, "rw"),
    ];
    let mut expected = owner_and_roles.to_vec();
    expected.sort();
    assert_eq!(executable, expected.join(","), "who may run the function");
    let secure = text(&server, "SELECT prosecdef::text || ':' || pg_get_userbyid(proowner) FROM pg_proc WHERE proname = 'record_support_event'").await?;
    assert_eq!(secure, format!("true:{}_t{}_owner", settings().prefix, hex(&tenant)));

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn no_login_is_superuser_or_can_create_roles_or_databases(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    let server = tenancy::admin(None)?;
    let superuser = text(&server, "SELECT rolname FROM pg_roles WHERE rolsuper LIMIT 1").await?;

    for mode in MODES {
        let name = login(mode);
        let attributes = text(
            &server,
            format!(
                "SELECT rolsuper::text || rolcreatedb::text || rolcreaterole::text || rolreplication::text
                        || rolbypassrls::text || rolinherit::text || rolcanlogin::text
                 FROM pg_roles WHERE rolname = '{name}'"
            ),
        )
        .await?;
        assert_eq!(
            attributes, "falsefalsefalsefalsefalsefalsetrue",
            "{name} is more than a login"
        );

        // What it can do is sign in to a tenant's database, and act as that tenant's role of its mode.
        let signed_in = executor_in(&database(&tenant), mode, None)?;
        allowed(&signed_in, "SELECT 1").await;
        for sql in [
            "CREATE DATABASE percobaan",
            "CREATE ROLE percobaan",
            "CREATE TABLE core.percobaan (id int)",
            "CREATE SCHEMA percobaan",
            "SELECT id FROM hrms.employees",
            "SELECT id FROM core.companies",
            "SELECT * FROM tenancy.tenant_identity",
            "SELECT core.record_support_event('1', 'opened', 'x')",
            "ALTER ROLE CURRENT_USER SUPERUSER",
        ] {
            denied(&signed_in, sql).await;
        }
        for role in [
            runtime_role(&tenant, "hrms"),
            runtime_role(&tenant, "core"),
            runtime_role(&tenant, "owner"),
            superuser.clone(),
        ] {
            let error = run(&signed_in, format!(r#"SET ROLE "{role}""#))
                .await
                .expect_err("not its to act as");
            assert!(error.to_string().contains("permission denied"), "{role}: {error}");
        }

        // The same login that opened the tenant's database is turned away from the account database,
        // so it is the privilege that refuses and not the password.
        let central = executor_in(&central_database(), mode, None)?;
        let error = run(&central, "SELECT 1")
            .await
            .expect_err("the account database is closed to it");
        assert!(error.to_string().contains("couldn't acquire a connection"), "{error}");
        let may_connect = text(
            &server,
            format!(
                "SELECT has_database_privilege('{name}', '{}', 'CONNECT')::text || has_database_privilege('{name}', '{}', 'CONNECT')::text",
                central_database(),
                database(&tenant)
            ),
        )
        .await?;
        assert_eq!(may_connect, "falsetrue", "{name}");
    }

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn another_applications_schema_in_the_same_database_is_closed_to_every_support_role(
    _app: Application,
) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    let server = inside(&tenant)?;
    // A tenant's database is shared by the applications; this is what another of them leaves in it,
    // and what somebody might leave in `public`.
    run(
        &server,
        "CREATE SCHEMA fatms;
         CREATE TABLE fatms.faktur (id bigint, nomor text, total numeric);
         INSERT INTO fatms.faktur VALUES (1, 'INV-1', 1000);
         CREATE TABLE public.catatan_lepas (id bigint, isi text);
         INSERT INTO public.catatan_lepas VALUES (1, 'rahasia')",
    )
    .await?;
    // Preparing support again, as after any release, must not open what it does not classify.
    support::provision(&tenant).await?;

    for mode in MODES {
        let connection = session(&tenant, mode)?;
        for sql in [
            "SELECT * FROM fatms.faktur",
            "SELECT id FROM fatms.faktur",
            "SELECT count(*) FROM fatms.faktur",
            "SELECT * FROM public.catatan_lepas",
            "INSERT INTO fatms.faktur VALUES (2, 'INV-2', 1)",
            "UPDATE fatms.faktur SET total = 0",
            "DELETE FROM fatms.faktur",
            "CREATE TABLE fatms.percobaan (id int)",
        ] {
            denied(&connection, sql).await;
        }

        // The same as the database itself counts it: no privilege of any kind on anything that is
        // not the schemas of the classification, wherever it sits.
        let role = support_role(&tenant, mode);
        let reachable: Option<i64> = server
            .query(
                "SELECT count(*) FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
                 WHERE n.nspname NOT IN ('pg_catalog', 'information_schema', 'pg_toast', 'core', 'hrms')
                 AND c.relkind IN ('r', 'p', 'v', 'm', 'f')
                 AND (has_any_column_privilege($1::name, c.oid, 'SELECT, INSERT, UPDATE, REFERENCES')
                      OR has_table_privilege($1::name, c.oid, 'SELECT, INSERT, UPDATE, DELETE, TRUNCATE, TRIGGER'))",
            )
            .bind(role.clone())
            .scalar()
            .await?;
        assert_eq!(
            reachable,
            Some(0),
            "{role} has a privilege in another application's schema"
        );
        let schemas: Option<i64> = server
            .query(
                "SELECT count(*) FROM pg_namespace
                 WHERE nspname NOT IN ('pg_catalog', 'information_schema', 'pg_toast', 'core', 'hrms', 'public')
                 AND nspname NOT LIKE 'pg_%' AND has_schema_privilege($1::name, oid, 'USAGE, CREATE')",
            )
            .bind(role.clone())
            .scalar()
            .await?;
        assert_eq!(schemas, Some(0), "{role} can get into another application's schema");
    }
    assert_eq!(
        text(&server, "SELECT count(*)::text FROM fatms.faktur").await?,
        "1",
        "nothing of it was touched"
    );

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn each_login_is_a_member_of_exactly_one_support_role(_app: Application) -> laravel::Result<()> {
    let first = tenant_with_hrms("maju-jaya").await?;
    let second = tenant_with_hrms("pt-lain").await?;
    let server = tenancy::admin(None)?;

    for mode in MODES {
        let name = login(mode);
        let memberships = text(
            &server,
            format!(
                "SELECT string_agg(granted.rolname, ',' ORDER BY granted.rolname)
                 FROM pg_auth_members JOIN pg_roles granted ON granted.oid = roleid
                 WHERE member = '{name}'::regrole"
            ),
        )
        .await?;
        // One role of its mode for each tenant, and never a role of another mode.
        let mut expected = [support_role(&first, mode), support_role(&second, mode)];
        expected.sort();
        assert_eq!(memberships, expected.join(","), "{name}");
    }

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn the_ro_login_cannot_raise_its_role_to_pii_or_rw_with_set_config_or_set_role(
    _app: Application,
) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;

    for higher in ["pii", "rw"] {
        let role = support_role(&tenant, higher);
        let ro = session(&tenant, "ro")?;
        let before = text(&ro, "SELECT current_user::text").await?;
        assert_eq!(before, support_role(&tenant, "ro"));

        for sql in [
            format!(r#"SET ROLE "{role}""#),
            format!(r#"SET LOCAL ROLE "{role}""#),
            format!("SELECT set_config('role', '{role}', true)"),
            format!("SELECT set_config('role', '{role}', false)"),
            format!(r#"RESET ROLE; SET ROLE "{role}""#),
            format!(r#"SET SESSION AUTHORIZATION "{role}""#),
        ] {
            let error = run(&ro, sql.clone())
                .await
                .expect_err(&format!("allowed: {sql}"))
                .to_string();
            assert!(
                error.contains("permission denied") || error.contains("invalid value"),
                "`{sql}` failed, but not for privilege: {error}"
            );
        }
        // Whatever it tried, it is still what it was, and still cannot read what the other can.
        assert_eq!(
            text(&ro, "SELECT current_user::text").await?,
            support_role(&tenant, "ro")
        );
        denied(&ro, "SELECT email FROM hrms.employees").await;
    }

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn the_pii_login_cannot_reach_ro_only_or_rw_privileges_by_set_role(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;

    for other in ["ro", "rw"] {
        let role = support_role(&tenant, other);
        let pii = session(&tenant, "pii")?;
        for sql in [
            format!(r#"SET ROLE "{role}""#),
            format!("SELECT set_config('role', '{role}', true)"),
        ] {
            let error = run(&pii, sql.clone())
                .await
                .expect_err(&format!("allowed: {sql}"))
                .to_string();
            assert!(
                error.contains("permission denied") || error.contains("invalid value"),
                "`{sql}` failed, but not for privilege: {error}"
            );
        }
    }
    // The rw login is as much a member of its own role alone: it cannot read as pii.
    let rw = session(&tenant, "rw")?;
    for other in ["ro", "pii"] {
        let error = run(&rw, format!(r#"SET ROLE "{}""#, support_role(&tenant, other)))
            .await
            .expect_err("a login of another mode")
            .to_string();
        assert!(error.contains("permission denied"), "{error}");
    }
    allowed(&session(&tenant, "pii")?, "SELECT email FROM hrms.employees").await;

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn the_old_single_executor_is_closed_by_provision(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    let server = tenancy::admin(None)?;
    let old = legacy_executor();
    let database = database(&tenant);

    // A server provisioned by the first design: one login that was a member of all three roles.
    run(
        &server,
        format!(
            r#"CREATE ROLE "{old}" LOGIN NOINHERIT PASSWORD 'whatever-it-was-before-0123456789';
            GRANT CONNECT ON DATABASE "{database}" TO "{old}";
            GRANT "{}" TO "{old}"; GRANT "{}" TO "{old}"; GRANT "{}" TO "{old}""#,
            support_role(&tenant, "ro"),
            support_role(&tenant, "pii"),
            support_role(&tenant, "rw")
        ),
    )
    .await?;
    let held = format!(
        "SELECT (SELECT count(*) FROM pg_auth_members WHERE member = '{old}'::regrole)::text
                || ':' || rolcanlogin::text || ':' || has_database_privilege('{old}', '{database}', 'CONNECT')::text
         FROM pg_roles WHERE rolname = '{old}'"
    );
    assert_eq!(text(&server, held.clone()).await?, "3:true:true");

    support::provision(&tenant).await?;

    assert_eq!(text(&server, held).await?, "0:false:false");
    let report = text(
        &server,
        format!(
            "SELECT count(*)::text FROM pg_roles WHERE rolname = '{old}' AND (rolcanlogin OR rolsuper OR rolcreatedb OR rolcreaterole)"
        ),
    )
    .await?;
    assert_eq!(report, "0");

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn the_support_roles_cannot_sign_in_and_own_nothing(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    let server = inside(&tenant)?;

    for mode in ["ro", "pii", "rw"] {
        let role = support_role(&tenant, mode);
        let attributes = text(
            &server,
            format!(
                "SELECT rolsuper::text || rolcreatedb::text || rolcreaterole::text || rolreplication::text
                        || rolbypassrls::text || rolinherit::text || rolcanlogin::text
                 FROM pg_roles WHERE rolname = '{role}'"
            ),
        )
        .await?;
        assert_eq!(attributes, "falsefalsefalsefalsefalsefalsefalse", "{role}");
        let owned = text(
            &server,
            format!(
                "SELECT ((SELECT count(*) FROM pg_class WHERE relowner = '{role}'::regrole)
                       + (SELECT count(*) FROM pg_proc WHERE proowner = '{role}'::regrole)
                       + (SELECT count(*) FROM pg_namespace WHERE nspowner = '{role}'::regrole)
                       + (SELECT count(*) FROM pg_database WHERE datdba = '{role}'::regrole))::text"
            ),
        )
        .await?;
        assert_eq!(
            owned, "0",
            "{role} owns something, and so could change its own privileges"
        );
    }

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn one_tenants_support_roles_reach_nothing_of_another(_app: Application) -> laravel::Result<()> {
    let first = tenant_with_hrms("maju-jaya").await?;
    let second = tenant_with_hrms("pt-lain").await?;

    for (own, other) in [(&first, &second), (&second, &first)] {
        for mode in ["ro", "pii", "rw"] {
            // A login may act as both tenants' roles of its mode; what the role has is where it was given.
            let there = executor_in(&database(other), mode, Some(&support_role(own, mode)))?;
            denied(&there, "SELECT id FROM hrms.employees").await;
            denied(&there, "SELECT core.record_support_event('1', 'opened', 'x')").await;
            let here = executor_in(&database(own), mode, Some(&support_role(other, mode)))?;
            denied(&here, "SELECT id FROM hrms.employees").await;
        }
    }
    allowed(&session(&first, "ro")?, "SELECT id FROM hrms.employees").await;

    Ok(())
}

/// Everything about who can do what in the tenant's database and on the server, as text.
async fn privileges_of(tenant: &Tenant) -> laravel::Result<String> {
    let database = database(tenant);
    let prefix = settings().prefix;
    let snapshot = text(
        &inside(tenant)?,
        format!(
            "SELECT string_agg(entry, E'\\n' ORDER BY entry) FROM (
                 SELECT 'relation ' || nspname || '.' || relname || ' ' || coalesce(relacl::text, '') AS entry
                   FROM pg_class JOIN pg_namespace ON pg_namespace.oid = relnamespace
                   WHERE nspname IN ('core', 'hrms', 'tenancy') AND relkind IN ('r', 'p', 'v', 'm', 'S')
                 UNION ALL
                 SELECT 'column ' || nspname || '.' || relname || '.' || attname || ' ' || attacl::text
                   FROM pg_attribute JOIN pg_class ON pg_class.oid = attrelid
                   JOIN pg_namespace ON pg_namespace.oid = relnamespace
                   WHERE attacl IS NOT NULL AND nspname IN ('core', 'hrms', 'tenancy')
                 UNION ALL
                 SELECT 'function ' || nspname || '.' || proname || ' ' || coalesce(proacl::text, '')
                   FROM pg_proc JOIN pg_namespace ON pg_namespace.oid = pronamespace
                   WHERE nspname IN ('core', 'hrms', 'tenancy')
                 UNION ALL
                 SELECT 'schema ' || nspname || ' ' || coalesce(nspacl::text, '')
                   FROM pg_namespace WHERE nspname IN ('core', 'hrms', 'tenancy', 'public')
                 UNION ALL
                 SELECT 'database ' || datname || ' ' || coalesce(datacl::text, '')
                   FROM pg_database WHERE datname = '{database}'
                 UNION ALL
                 SELECT 'role ' || rolname || ' ' || rolsuper || rolcreatedb || rolcreaterole || rolinherit || rolcanlogin
                   FROM pg_roles WHERE starts_with(rolname, '{prefix}_')
                 UNION ALL
                 SELECT 'member ' || pg_get_userbyid(member) || ' of ' || pg_get_userbyid(roleid)
                   FROM pg_auth_members WHERE starts_with(pg_get_userbyid(member), '{prefix}_')
             ) AS entries"
        ),
    )
    .await?;

    Ok(snapshot)
}

#[laravel::test(app = app_with_hrms)]
async fn provision_twice_changes_nothing(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    let before = privileges_of(&tenant).await?;
    assert!(before.contains(&support_role(&tenant, "pii")), "{before}");
    assert!(
        before.contains("column hrms.employees.email"),
        "the sensitive columns were granted by column"
    );

    support::provision(&tenant).await?;
    support::provision(&tenant).await?;
    provisioner::reconcile(tenant.id).await?;

    assert_eq!(privileges_of(&tenant).await?, before);

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn provisioning_a_tenant_prepares_support_without_being_asked(_app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let tenant = tenants::create(&user, "maju-jaya", "maju-jaya").await?;
    let tenant = Tenant::find_or_fail(tenant.id).await?;
    let server = tenancy::admin(None)?;

    for mode in ["ro", "pii", "rw"] {
        let role = support_role(&tenant, mode);
        let count = text(
            &server,
            format!("SELECT count(*)::text FROM pg_roles WHERE rolname = '{role}'"),
        )
        .await?;
        assert_eq!(count, "1", "{role}");
    }
    // Before HRMS is on, there is nothing of it to read.
    let before = run(&session(&tenant, "pii")?, "SELECT id FROM hrms.employees").await;
    assert!(before.is_err());
    tenants::activate(&tenant, "hrms").await?;
    allowed(&session(&tenant, "pii")?, "SELECT email FROM hrms.employees").await;

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn a_suspended_tenant_closes_every_logins_way_in(app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    let server = tenancy::admin(None)?;
    let may_connect = |mode: &str| {
        format!(
            "SELECT has_database_privilege('{}', '{}', 'CONNECT')::text",
            login(mode),
            database(&tenant)
        )
    };
    for mode in MODES {
        allowed(&executor_in(&database(&tenant), mode, None)?, "SELECT 1").await;
        assert_eq!(text(&server, may_connect(mode)).await?, "true");
    }

    app.command("tenants:suspend maju-jaya").await.assert_successful();
    for mode in MODES {
        let error = run(&executor_in(&database(&tenant), mode, None)?, "SELECT 1")
            .await
            .expect_err("a suspended tenant is closed to support too")
            .to_string();
        assert!(error.contains("couldn't acquire a connection"), "{error}");
        assert_eq!(text(&server, may_connect(mode)).await?, "false");
    }

    app.command("tenants:resume maju-jaya").await.assert_successful();
    for mode in MODES {
        allowed(&session(&tenant, mode)?, "SELECT 1").await;
    }
    allowed(&session(&tenant, "ro")?, "SELECT id FROM hrms.employees").await;

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn the_privilege_audit_names_the_three_logins_and_nothing_else(app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    let server = tenancy::admin(None)?;
    let inside = inside(&tenant)?;
    let pii = support_role(&tenant, "pii");

    let audit = app.command("tenants:audit-privileges").await;
    audit.assert_successful();
    for mode in MODES {
        audit.assert_error_output_contains(&login(mode));
    }
    // No other login is excepted: the first design's single executor is not named any more.
    let output = audit.error_output();
    assert!(!output.contains(&legacy_executor()), "{output}");
    assert_eq!(output.matches("Pengecualian:").count(), 3, "{output}");

    let ro = support_role(&tenant, "ro");
    let rw = support_role(&tenant, "rw");
    let core = runtime_role(&tenant, "core");
    let hrms = runtime_role(&tenant, "hrms");
    let central = central_database();
    let (ro_login, pii_login, rw_login) = (login("ro"), login("pii"), login("rw"));
    // Each breaks what the audit is there to hold, and the audit says so.
    for (inside_database, grant, revoke) in [
        (
            true,
            format!(r#"GRANT SELECT ON hrms.audit_events TO "{ro}""#),
            format!(r#"REVOKE SELECT ON hrms.audit_events FROM "{ro}""#),
        ),
        (
            true,
            format!(r#"GRANT SELECT (email) ON hrms.employees TO "{ro}""#),
            format!(r#"REVOKE SELECT (email) ON hrms.employees FROM "{ro}""#),
        ),
        (
            true,
            format!(r#"GRANT SELECT ON hrms.face_references TO "{ro}""#),
            format!(r#"REVOKE SELECT ON hrms.face_references FROM "{ro}""#),
        ),
        (
            true,
            format!(r#"GRANT INSERT ON hrms.employees TO "{rw}""#),
            format!(r#"REVOKE INSERT ON hrms.employees FROM "{rw}""#),
        ),
        (
            true,
            format!(r#"GRANT UPDATE (status) ON hrms.employees TO "{ro}""#),
            format!(r#"REVOKE UPDATE (status) ON hrms.employees FROM "{ro}""#),
        ),
        (
            true,
            format!(r#"GRANT SELECT ON core.companies TO "{ro}""#),
            format!(r#"REVOKE SELECT ON core.companies FROM "{ro}""#),
        ),
        (
            true,
            format!(r#"GRANT USAGE ON SCHEMA tenancy TO "{ro}""#),
            format!(r#"REVOKE USAGE ON SCHEMA tenancy FROM "{ro}""#),
        ),
        (
            true,
            format!(r#"GRANT CREATE ON SCHEMA hrms TO "{ro}""#),
            format!(r#"REVOKE CREATE ON SCHEMA hrms FROM "{ro}""#),
        ),
        (
            true,
            format!(r#"GRANT SELECT ON core.support_events TO "{core}""#),
            format!(r#"REVOKE SELECT ON core.support_events FROM "{core}""#),
        ),
        (
            true,
            format!(r#"GRANT INSERT ON core.support_events TO "{hrms}""#),
            format!(r#"REVOKE INSERT ON core.support_events FROM "{hrms}""#),
        ),
        (
            true,
            format!(r#"GRANT EXECUTE ON FUNCTION core.record_support_event(text, text, text) TO "{core}""#),
            format!(r#"REVOKE EXECUTE ON FUNCTION core.record_support_event(text, text, text) FROM "{core}""#),
        ),
        // Writing beyond what `WRITABLE` names, by table, by column, and by what a table lets it do.
        (
            true,
            format!(r#"GRANT UPDATE (status) ON hrms.employees TO "{rw}""#),
            format!(r#"REVOKE UPDATE (status) ON hrms.employees FROM "{rw}""#),
        ),
        (
            true,
            format!(r#"GRANT DELETE ON hrms.departments TO "{rw}""#),
            format!(r#"REVOKE DELETE ON hrms.departments FROM "{rw}""#),
        ),
        (
            true,
            format!(r#"GRANT UPDATE (code) ON hrms.departments TO "{rw}""#),
            format!(r#"REVOKE UPDATE (code) ON hrms.departments FROM "{rw}""#),
        ),
        (
            true,
            format!(r#"GRANT INSERT (id) ON hrms.departments TO "{rw}""#),
            format!(r#"REVOKE INSERT (id) ON hrms.departments FROM "{rw}""#),
        ),
        (
            true,
            format!(r#"GRANT TRUNCATE ON hrms.departments TO "{rw}""#),
            format!(r#"REVOKE TRUNCATE ON hrms.departments FROM "{rw}""#),
        ),
        (
            true,
            format!(r#"GRANT TRIGGER ON hrms.departments TO "{rw}""#),
            format!(r#"REVOKE TRIGGER ON hrms.departments FROM "{rw}""#),
        ),
        (
            true,
            format!(r#"GRANT SELECT ON hrms.leave_requests TO "{rw}""#),
            format!(r#"REVOKE SELECT ON hrms.leave_requests FROM "{rw}""#),
        ),
        (
            true,
            format!(r#"GRANT INSERT ON hrms.audit_events TO "{rw}""#),
            format!(r#"REVOKE INSERT ON hrms.audit_events FROM "{rw}""#),
        ),
        (
            true,
            format!(r#"GRANT USAGE ON SEQUENCE hrms.employees_id_seq TO "{rw}""#),
            format!(r#"REVOKE USAGE ON SEQUENCE hrms.employees_id_seq FROM "{rw}""#),
        ),
        (
            true,
            format!(r#"GRANT USAGE ON SCHEMA tenancy TO "{rw}""#),
            format!(r#"REVOKE USAGE ON SCHEMA tenancy FROM "{rw}""#),
        ),
        (
            false,
            format!(r#"ALTER ROLE "{ro_login}" CREATEDB"#),
            format!(r#"ALTER ROLE "{ro_login}" NOCREATEDB"#),
        ),
        (
            false,
            format!(r#"ALTER ROLE "{pii_login}" CREATEROLE"#),
            format!(r#"ALTER ROLE "{pii_login}" NOCREATEROLE"#),
        ),
        (
            false,
            format!(r#"ALTER ROLE "{rw_login}" INHERIT"#),
            format!(r#"ALTER ROLE "{rw_login}" NOINHERIT"#),
        ),
        (
            false,
            format!(r#"GRANT "{hrms}" TO "{ro_login}""#),
            format!(r#"REVOKE "{hrms}" FROM "{ro_login}""#),
        ),
        // Two modes in one login is the escalation the logins are there to prevent.
        (
            false,
            format!(r#"GRANT "{pii}" TO "{ro_login}""#),
            format!(r#"REVOKE "{pii}" FROM "{ro_login}""#),
        ),
        (
            false,
            format!(r#"GRANT "{rw}" TO "{pii_login}""#),
            format!(r#"REVOKE "{rw}" FROM "{pii_login}""#),
        ),
        (
            false,
            format!(r#"GRANT "{ro}" TO "{rw_login}""#),
            format!(r#"REVOKE "{ro}" FROM "{rw_login}""#),
        ),
        (
            false,
            format!(r#"GRANT CONNECT ON DATABASE "{central}" TO "{pii_login}""#),
            format!(r#"REVOKE CONNECT ON DATABASE "{central}" FROM "{pii_login}""#),
        ),
        (
            true,
            format!(r#"GRANT SELECT ON core.companies TO "{ro_login}""#),
            format!(r#"REVOKE SELECT ON core.companies FROM "{ro_login}""#),
        ),
        (
            false,
            format!(r#"GRANT "{ro}" TO "{hrms}""#),
            format!(r#"REVOKE "{ro}" FROM "{hrms}""#),
        ),
        (
            false,
            format!(r#"ALTER ROLE "{ro}" LOGIN"#),
            format!(r#"ALTER ROLE "{ro}" NOLOGIN"#),
        ),
    ] {
        let place = if inside_database { &inside } else { &server };
        run(place, grant.clone()).await?;
        app.command("tenants:audit-privileges").await.assert_failed();
        run(place, revoke.clone()).await?;
        app.command("tenants:audit-privileges").await.assert_successful();
    }

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn support_provision_runs_from_the_terminal_and_can_be_repeated(app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    let before = privileges_of(&tenant).await?;

    for _ in 0..2 {
        app.command("tenants:support-provision maju-jaya")
            .await
            .assert_successful()
            .assert_output_contains("maju-jaya");
    }
    app.command("tenants:support-provision").await.assert_successful();
    app.command("tenants:support-provision tidak-ada").await.assert_failed();

    assert_eq!(privileges_of(&tenant).await?, before);

    Ok(())
}

#[laravel::test]
async fn a_support_login_that_is_not_the_one_of_its_mode_is_refused(_app: Application) {
    for url in [
        // Another user's name, another mode's login, a short password, and characters a URL would
        // have to escape.
        "postgres://someone:test-support-ro-login-password-01@127.0.0.1/postgres",
        "postgres://esastest_support_pii_login:test-support-ro-login-password-01@127.0.0.1/postgres",
        "postgres://esastest_support_ro_login:short@127.0.0.1/postgres",
        "postgres://esastest_support_ro_login:has space and !!! in the password 01@127.0.0.1/postgres",
    ] {
        let login = tenancy::credentials::support_password_in(url, "esastest_support_ro_login");
        assert!(login.is_err(), "{url} was accepted");
    }
    let login = tenancy::credentials::support_password_in(
        "postgres://esastest_support_ro_login:test-support-ro-login-password-01@127.0.0.1/postgres",
        "esastest_support_ro_login",
    );
    assert_eq!(login.unwrap(), "test-support-ro-login-password-01");
}

fn app_without_a_support_login() -> Application {
    app::testing::configure()
        .with_services(|app| {
            app.instance(TenantMigrations::bundled());
        })
        .with_config(|config, _| {
            let settings = config.section_mut::<Tenancy>();
            settings.support_ro_url = None;
            settings.support_pii_url = None;
            settings.support_rw_url = None;
        })
        .create()
}

#[laravel::test(app = app_with_hrms)]
async fn provision_gives_each_login_the_password_its_support_url_names(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    let server = tenancy::admin(None)?;

    for mode in MODES {
        let name = login(mode);
        let can_sign_in = format!("SELECT rolcanlogin::text FROM pg_roles WHERE rolname = '{name}'");

        run(&server, format!(r#"ALTER ROLE "{name}" NOLOGIN"#)).await?;
        support::provision(&tenant).await?;

        assert_eq!(text(&server, can_sign_in).await?, "true", "{name}");
        allowed(&executor_in(&database(&tenant), mode, None)?, "SELECT 1").await;
    }

    Ok(())
}

#[laravel::test(app = app_without_a_support_login)]
async fn without_a_support_url_the_logins_are_made_but_cannot_sign_in(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    let server = tenancy::admin(None)?;

    for mode in MODES {
        let name = login(mode);
        let attributes = format!(
            "SELECT rolcanlogin::text || rolsuper::text || rolcreatedb::text FROM pg_roles WHERE rolname = '{name}'"
        );

        assert_eq!(text(&server, attributes.clone()).await?, "falsefalsefalse", "{name}");

        // A login someone opened by hand is not closed by a provisioner that has no password to set.
        run(&server, format!(r#"ALTER ROLE "{name}" LOGIN"#)).await?;
        support::provision(&tenant).await?;
        assert_eq!(text(&server, attributes).await?, "truefalsefalse", "{name}");
    }

    Ok(())
}

/// A department and an employee to change, put there by the server's own administrator.
async fn organisation(tenant: &Tenant) -> laravel::Result<(String, String)> {
    let server = inside(tenant)?;
    let department = text(
        &server,
        "INSERT INTO hrms.departments (tenant_id, code, name, created_at, updated_at)
         VALUES (1, 'KEU', 'Keuangan', now(), now()) RETURNING id::text",
    )
    .await?;
    let employee = text(
        &server,
        "INSERT INTO hrms.employees (tenant_id, employee_number, full_name, email, phone, status, created_at, updated_at)
         VALUES (1, 'E-1', 'Budi', 'budi@rahasia.test', '0812', 'active', now(), now()) RETURNING id::text",
    )
    .await?;

    Ok((department, employee))
}

#[laravel::test(app = app_with_hrms)]
async fn rw_can_update_an_allowed_column(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    let (department, employee) = organisation(&tenant).await?;
    let rw = session(&tenant, "rw")?;
    let server = inside(&tenant)?;

    allowed(
        &rw,
        &format!("UPDATE hrms.departments SET name = 'Keuangan dan Pajak' WHERE id = {department}"),
    )
    .await;
    allowed(
        &rw,
        &format!("UPDATE hrms.employees SET full_name = 'Budi Santoso' WHERE id = {employee}"),
    )
    .await;
    allowed(
        &rw,
        &format!("UPDATE hrms.employees SET hire_date = '2024-01-15', updated_at = now() WHERE id = {employee}"),
    )
    .await;
    assert_eq!(
        text(
            &server,
            format!("SELECT name FROM hrms.departments WHERE id = {department}")
        )
        .await?,
        "Keuangan dan Pajak"
    );
    assert_eq!(
        text(
            &server,
            format!("SELECT full_name FROM hrms.employees WHERE id = {employee}")
        )
        .await?,
        "Budi Santoso"
    );

    // New rows only where the table says so, with the id the table itself gives.
    allowed(
        &rw,
        "INSERT INTO hrms.departments (tenant_id, code, name, created_at, updated_at)
         VALUES (1, 'SDM', 'Sumber Daya Manusia', now(), now()) RETURNING id",
    )
    .await;
    allowed(
        &rw,
        "INSERT INTO hrms.positions (tenant_id, code, title, level, created_at, updated_at)
         VALUES (1, 'MGR', 'Manajer', 3, now(), now()) RETURNING id",
    )
    .await;
    allowed(
        &rw,
        &format!("SELECT id, tenant_id, code, name FROM hrms.departments WHERE id = {department}"),
    )
    .await;
    assert_eq!(text(&server, "SELECT count(*)::text FROM hrms.departments").await?, "2");

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn rw_cannot_insert_a_column_that_decides_who_approves(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    let (_, employee) = organisation(&tenant).await?;
    let rw = session(&tenant, "rw")?;
    let server = inside(&tenant)?;

    for (table, column) in [
        ("departments", "head_employee_id"),
        ("departments", "parent_id"),
        ("positions", "department_id"),
    ] {
        assert_eq!(
            text(
                &server,
                format!(
                    "SELECT has_column_privilege('{}', 'hrms.{table}', '{column}', 'INSERT')::text",
                    support_role(&tenant, "rw")
                )
            )
            .await?,
            "false",
            "{table}.{column} can be inserted by the write role"
        );
    }
    denied(
        &rw,
        &format!(
            "INSERT INTO hrms.departments (tenant_id, code, name, head_employee_id, created_at, updated_at)
             VALUES (1, 'FIN', 'Finance', {employee}, now(), now())"
        ),
    )
    .await;
    denied(
        &rw,
        "INSERT INTO hrms.departments (tenant_id, code, name, parent_id, created_at, updated_at)
         VALUES (1, 'FIN', 'Finance', 1, now(), now())",
    )
    .await;
    allowed(
        &rw,
        "INSERT INTO hrms.departments (tenant_id, code, name, created_at, updated_at)
         VALUES (1, 'FIN', 'Finance', now(), now())",
    )
    .await;

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn rw_cannot_update_a_sensitive_column(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    let (_, employee) = organisation(&tenant).await?;
    let rw = session(&tenant, "rw")?;

    for sql in [
        format!("UPDATE hrms.employees SET email = 'x@y.z' WHERE id = {employee}"),
        format!("UPDATE hrms.employees SET phone = '1' WHERE id = {employee}"),
        format!("UPDATE hrms.employees SET address = 'x' WHERE id = {employee}"),
        format!("UPDATE hrms.employees SET birth_date = '1990-01-01' WHERE id = {employee}"),
        format!("UPDATE hrms.employees SET gender = 'x' WHERE id = {employee}"),
        // Nor can it read them, in a RETURNING, a WHERE or a SET that copies one.
        format!("UPDATE hrms.employees SET full_name = 'x' WHERE id = {employee} RETURNING email"),
        "UPDATE hrms.employees SET full_name = 'x' WHERE email = 'budi@rahasia.test'".to_owned(),
        "UPDATE hrms.employees SET full_name = email".to_owned(),
        "SELECT email FROM hrms.employees".to_owned(),
        "SELECT * FROM hrms.employees".to_owned(),
        "INSERT INTO hrms.employees (tenant_id, employee_number, full_name, email, created_at, updated_at) VALUES (1, 'E-2', 'x', 'x@y.z', now(), now())"
            .to_owned(),
    ] {
        denied(&rw, &sql).await;
    }

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn rw_cannot_update_a_column_outside_writable(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    let (department, employee) = organisation(&tenant).await?;
    let rw = session(&tenant, "rw")?;

    for sql in [
        // Open to read, and still not for it to change.
        format!("UPDATE hrms.employees SET employee_number = 'E-9' WHERE id = {employee}"),
        format!("UPDATE hrms.employees SET status = 'terminated' WHERE id = {employee}"),
        format!("UPDATE hrms.employees SET user_id = 7 WHERE id = {employee}"),
        format!("UPDATE hrms.employees SET tenant_id = 2 WHERE id = {employee}"),
        format!("UPDATE hrms.employees SET deleted_at = now() WHERE id = {employee}"),
        format!("UPDATE hrms.employees SET id = 99 WHERE id = {employee}"),
        format!("UPDATE hrms.departments SET code = 'XXX' WHERE id = {department}"),
        format!("UPDATE hrms.departments SET parent_id = 1 WHERE id = {department}"),
        format!("UPDATE hrms.departments SET tenant_id = 2 WHERE id = {department}"),
        "UPDATE hrms.positions SET level = 9".to_owned(),
        "UPDATE hrms.positions SET code = 'X'".to_owned(),
        // Tables outside the list, among them the ones about who may do what.
        "UPDATE hrms.roles SET name = 'owner'".to_owned(),
        "UPDATE hrms.model_has_roles SET role_id = 1".to_owned(),
        "UPDATE hrms.model_has_permissions SET permission_id = 1".to_owned(),
        "UPDATE hrms.employee_access SET status = 'active'".to_owned(),
        "UPDATE hrms.reporting_lines SET manager_id = 1".to_owned(),
        "UPDATE hrms.leave_requests SET status = 'approved'".to_owned(),
        "UPDATE hrms.salaries SET basic = 1".to_owned(),
        "INSERT INTO hrms.roles (name, guard_name, created_at, updated_at) VALUES ('x', 'web', now(), now())".to_owned(),
        "INSERT INTO hrms.employee_access (tenant_id, employee_id, email, status) VALUES (1, 1, 'x', 'active')".to_owned(),
        // What a table may not do, though other tables may.
        "INSERT INTO hrms.employees (tenant_id, employee_number, full_name, created_at, updated_at) VALUES (1, 'E-2', 'x', now(), now())"
            .to_owned(),
        "DELETE FROM hrms.employees".to_owned(),
        "DELETE FROM hrms.departments".to_owned(),
        "DELETE FROM hrms.positions".to_owned(),
        "INSERT INTO hrms.departments (id, tenant_id, code, name, created_at, updated_at) VALUES (900, 1, 'X', 'X', now(), now())"
            .to_owned(),
    ] {
        denied(&rw, &sql).await;
    }

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn rw_reads_only_the_open_columns_of_the_tables_it_may_write(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    let rw = session(&tenant, "rw")?;

    allowed(
        &rw,
        "SELECT id, tenant_id, employee_number, full_name, status FROM hrms.employees",
    )
    .await;
    for sql in [
        "SELECT id FROM hrms.leave_requests",
        "SELECT id FROM hrms.reporting_lines",
        "SELECT id FROM hrms.roles",
        "SELECT role_id FROM hrms.model_has_roles",
        "SELECT id FROM hrms.employee_access",
        "SELECT basic FROM hrms.salaries",
        "SELECT id FROM core.companies",
        "SELECT * FROM hrms.employees",
        "SELECT address FROM hrms.employees",
    ] {
        denied(&rw, sql).await;
    }

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn rw_cannot_write_audit_outbox_inbox_migrations_or_tenant_identity(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    let rw = session(&tenant, "rw")?;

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
        "core.migrations",
    ] {
        for sql in [
            format!("SELECT * FROM {table}"),
            format!("INSERT INTO {table} DEFAULT VALUES"),
            format!("UPDATE {table} SET id = id"),
            format!("DELETE FROM {table}"),
            format!("TRUNCATE {table}"),
        ] {
            denied(&rw, &sql).await;
        }
    }

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn rw_cannot_truncate_or_alter_or_disable_triggers(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    let rw = session(&tenant, "rw")?;

    for sql in [
        "TRUNCATE hrms.departments",
        "TRUNCATE hrms.employees",
        "TRUNCATE hrms.audit_events",
        "ALTER TABLE hrms.departments DISABLE TRIGGER ALL",
        "ALTER TABLE hrms.audit_events DISABLE TRIGGER audit_events_append_only",
        "ALTER TABLE hrms.audit_events DISABLE TRIGGER USER",
        "ALTER TABLE hrms.departments ADD COLUMN x int",
        "ALTER TABLE hrms.departments OWNER TO CURRENT_USER",
        "DROP TABLE hrms.departments",
        "DROP TRIGGER audit_events_append_only ON hrms.audit_events",
        "CREATE TRIGGER x BEFORE INSERT ON hrms.departments FOR EACH ROW EXECUTE FUNCTION hrms.refuse_audit_change()",
        "CREATE INDEX x ON hrms.departments (name)",
        "CREATE TABLE hrms.x (id int)",
        "GRANT ALL ON hrms.departments TO PUBLIC",
        "GRANT SELECT ON hrms.salaries TO CURRENT_USER",
        "COMMENT ON TABLE hrms.departments IS 'x'",
        "SET session_replication_role = replica",
        "ALTER ROLE CURRENT_USER SUPERUSER",
        "CREATE FUNCTION hrms.x() RETURNS int LANGUAGE sql AS 'SELECT 1'",
    ] {
        denied(&rw, sql).await;
    }

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn an_audit_row_stays_append_only_even_for_rw(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    let server = inside(&tenant)?;
    run(
        &server,
        "INSERT INTO hrms.audit_events (tenant_id, action) VALUES (1, 'employee_created')",
    )
    .await?;
    let rw = session(&tenant, "rw")?;

    for sql in [
        "UPDATE hrms.audit_events SET action = 'diubah'",
        "DELETE FROM hrms.audit_events",
        "TRUNCATE hrms.audit_events",
        "INSERT INTO hrms.audit_events (tenant_id, action) VALUES (1, 'palsu')",
    ] {
        denied(&rw, sql).await;
    }

    // Were the privilege ever given by mistake, the table still refuses, as it does the owner.
    let rw_role = support_role(&tenant, "rw");
    run(
        &server,
        format!(r#"GRANT UPDATE, DELETE ON hrms.audit_events TO "{rw_role}""#),
    )
    .await?;
    for sql in [
        "UPDATE hrms.audit_events SET action = 'diubah'",
        "DELETE FROM hrms.audit_events",
    ] {
        let error = run(&rw, sql).await.expect_err(sql).to_string();
        assert!(error.contains("append-only"), "{sql}: {error}");
    }
    assert_eq!(
        text(&server, "SELECT string_agg(action, ',') FROM hrms.audit_events").await?,
        "employee_created"
    );

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn the_rw_login_cannot_raise_its_role_to_pii(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;

    for higher in ["pii", "ro"] {
        let role = support_role(&tenant, higher);
        let rw = session(&tenant, "rw")?;
        assert_eq!(
            text(&rw, "SELECT current_user::text").await?,
            support_role(&tenant, "rw")
        );

        for sql in [
            format!(r#"SET ROLE "{role}""#),
            format!(r#"SET LOCAL ROLE "{role}""#),
            format!("SELECT set_config('role', '{role}', true)"),
            format!("SELECT set_config('role', '{role}', false)"),
            format!(r#"SET SESSION AUTHORIZATION "{role}""#),
        ] {
            let error = run(&rw, sql.clone())
                .await
                .expect_err(&format!("allowed: {sql}"))
                .to_string();
            assert!(
                error.contains("permission denied") || error.contains("invalid value"),
                "`{sql}` failed, but not for privilege: {error}"
            );
        }
        assert_eq!(
            text(&rw, "SELECT current_user::text").await?,
            support_role(&tenant, "rw")
        );
        denied(&rw, "SELECT email FROM hrms.employees").await;
    }

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn every_writable_table_and_column_exists_and_is_open_in_the_registry(_app: Application) -> laravel::Result<()> {
    use app::tenancy::support::classification::{HIDDEN, WRITABLE, registry};

    let tenant = tenant_with_hrms("maju-jaya").await?;
    let server = inside(&tenant)?;
    assert!(
        !WRITABLE.is_empty(),
        "nothing is writable, so no change could ever be carried out"
    );

    for spec in WRITABLE {
        let table = spec.table;
        let classified = registry("hrms")
            .iter()
            .find(|known| known.table == table)
            .unwrap_or_else(|| panic!("{table} is writable but not classified"));
        assert!(!HIDDEN.contains(&table), "{table} is writable and hidden");
        let present = text(
            &server,
            format!(
                "SELECT coalesce(string_agg(attname, ',' ORDER BY attnum), '') FROM pg_attribute
                 WHERE attrelid = to_regclass('hrms.{table}') AND attnum > 0 AND NOT attisdropped"
            ),
        )
        .await?;
        let present: Vec<&str> = present.split(',').filter(|name| !name.is_empty()).collect();
        assert!(
            !present.is_empty(),
            "{table} is writable but the schema has no such table"
        );
        assert!(present.contains(&"id"), "{table} has no id to key a change by");
        assert!(
            !spec.insert_columns.is_empty() || spec.delete || !spec.update_columns.is_empty(),
            "{table} is listed and can do nothing"
        );

        for column in spec.update_columns {
            assert!(present.contains(column), "{table}.{column} does not exist");
            assert!(
                classified.open.contains(column),
                "{table}.{column} is writable but not open"
            );
            assert!(
                !classified.sensitive.contains(column),
                "{table}.{column} is writable and sensitive"
            );
            assert!(
                !["id", "tenant_id"].contains(column),
                "{table}.{column} is a key, which no change may rewrite"
            );
            // A key other tables point at changes them too, with the owner's rights.
            let referenced = text(
                &server,
                format!(
                    "SELECT count(*)::text FROM pg_constraint c
                     JOIN pg_attribute a ON a.attrelid = c.confrelid AND a.attnum = ANY (c.confkey)
                     WHERE c.contype = 'f' AND c.confrelid = to_regclass('hrms.{table}') AND a.attname = '{column}'"
                ),
            )
            .await?;
            assert_eq!(referenced, "0", "{table}.{column} is the target of a foreign key");
        }

        for column in spec.insert_columns {
            assert!(present.contains(column), "{table}.{column} does not exist");
            assert!(
                classified.open.contains(column) && !classified.sensitive.contains(column),
                "{table}.{column} is insertable but not open"
            );
            assert!(*column != "id", "{table}.id is given by the table, not by a change");
            assert!(
                !["head_employee_id", "parent_id", "department_id"].contains(column),
                "{table}.{column} decides who approves or who is above, and no new row may set it"
            );
        }
        if !spec.insert_columns.is_empty() {
            // What a new row must carry has to be something a change may set.
            let required = text(
                &server,
                format!(
                    "SELECT coalesce(string_agg(attname, ','), '') FROM pg_attribute
                     WHERE attrelid = to_regclass('hrms.{table}') AND attnum > 0 AND NOT attisdropped
                     AND attnotnull AND NOT atthasdef AND attidentity = '' "
                ),
            )
            .await?;
            for column in required.split(',').filter(|name| !name.is_empty()) {
                assert!(
                    spec.insert_columns.contains(&column) && column != "id",
                    "{table}.{column} is required in a new row and a change cannot set it"
                );
            }
        }
        if spec.delete {
            let pointing = text(
                &server,
                format!(
                    "SELECT count(*)::text FROM pg_constraint
                     WHERE contype = 'f' AND confrelid = to_regclass('hrms.{table}')"
                ),
            )
            .await?;
            assert_eq!(
                pointing, "0",
                "{table} is deletable and other tables point at it, with cascades"
            );
        }
    }

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn provision_takes_back_a_write_that_writable_does_not_name(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    let (_, employee) = organisation(&tenant).await?;
    let server = inside(&tenant)?;
    let rw_role = support_role(&tenant, "rw");

    run(
        &server,
        format!(
            r#"GRANT UPDATE (status, email) ON hrms.employees TO "{rw_role}";
               GRANT DELETE ON hrms.departments TO "{rw_role}";
               GRANT INSERT ON hrms.employees TO "{rw_role}";
               GRANT SELECT ON hrms.leave_requests TO "{rw_role}""#
        ),
    )
    .await?;
    let rw = session(&tenant, "rw")?;
    allowed(
        &rw,
        &format!("UPDATE hrms.employees SET status = 'terminated' WHERE id = {employee}"),
    )
    .await;
    allowed(&rw, "DELETE FROM hrms.departments WHERE id < 0").await;

    support::provision(&tenant).await?;

    let rw = session(&tenant, "rw")?;
    denied(
        &rw,
        &format!("UPDATE hrms.employees SET status = 'active' WHERE id = {employee}"),
    )
    .await;
    denied(&rw, "UPDATE hrms.employees SET email = 'x'").await;
    denied(&rw, "DELETE FROM hrms.departments WHERE id < 0").await;
    denied(&rw, "SELECT id FROM hrms.leave_requests").await;
    allowed(
        &rw,
        &format!("UPDATE hrms.employees SET full_name = 'Budi' WHERE id = {employee}"),
    )
    .await;

    Ok(())
}
