//! Support sessions and the worker that runs their statements, against a real server and the real
//! HRMS migrations. What a read may reach is the database's decision; these show that what the
//! worker does on top of it holds: who may ask, what is written down, and what is kept.

use std::time::Instant;

use app::actions::tenants;
use app::jobs::RunSupportStatement;
use app::models::{
    ClosedBy, StatementStatus, SupportEvent, SupportEventKind, SupportMode, SupportRole, SupportSession,
    SupportStatement, Tenant, User,
};
use app::tenancy::migrator::TenantMigrations;
use app::tenancy::support::{executor, session};
use app::tenancy::{self};
use laravel::db::AnyConnection;
use laravel::db::sqlx::AssertSqlSafe;
use laravel::model::create;
use laravel::queue;
use laravel::testing::prelude::*;

fn app_with_hrms() -> Application {
    app::testing::configure()
        .with_services(|app| {
            app.instance(TenantMigrations::bundled());
        })
        .create()
}

async fn tenant_with_hrms(slug: &str) -> laravel::Result<Tenant> {
    let owner = User::factory().create().await?;
    let tenant = tenants::create(&owner, slug, slug).await?;
    tenants::activate(&tenant, "hrms").await?;

    Tenant::find_or_fail(tenant.id).await
}

async fn operator() -> laravel::Result<User> {
    let user = User::factory()
        .with_two_factor("GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ")
        .support(SupportRole::Operator)
        .create()
        .await?;

    User::find_or_fail(user.id).await
}

fn inside(tenant: &Tenant) -> laravel::Result<AnyConnection> {
    tenancy::admin(Some(tenant.database_name.as_deref().unwrap()))
}

async fn run(connection: &AnyConnection, sql: impl Into<String>) -> laravel::Result<()> {
    connection.query(AssertSqlSafe(sql.into())).unprepared().await?;

    Ok(())
}

async fn text(connection: &AnyConnection, sql: impl Into<String>) -> laravel::Result<String> {
    let value: Option<String> = connection.query(AssertSqlSafe(sql.into())).scalar().await?;

    Ok(value.unwrap_or_default())
}

/// Employees with a name and a private address, which the roles see differently.
async fn employees(tenant: &Tenant, count: u32, prefix: &str) -> laravel::Result<()> {
    run(
        &inside(tenant)?,
        format!(
            "INSERT INTO hrms.employees (tenant_id, employee_number, full_name, email, status, created_at, updated_at)
             SELECT 1, '{prefix}-' || n, '{prefix} ' || n, '{prefix}.' || n || '@rahasia.test', 'active', now(), now()
             FROM generate_series(1, {count}) AS n"
        ),
    )
    .await
}

async fn open(operator: &User, tenant: &Tenant, mode: SupportMode) -> laravel::Result<SupportSession> {
    session::open(
        operator,
        tenant,
        "TKT-100",
        "Memeriksa laporan karyawan yang selisih",
        mode,
    )
    .await
}

async fn ask(session: &SupportSession, operator: &User, sql: &str) -> laravel::Result<SupportStatement> {
    executor::submit(session, operator, sql).await
}

async fn tenant_events(tenant: &Tenant) -> laravel::Result<String> {
    text(
        &inside(tenant)?,
        "SELECT coalesce(string_agg(kind || ':' || session_id, ',' ORDER BY id), '') FROM core.support_events",
    )
    .await
}

fn only_value(set: &executor::ResultSet) -> Option<&str> {
    set.rows.first()?.first()?.as_deref()
}

#[laravel::test(app = app_with_hrms)]
async fn a_read_runs_as_support_ro_and_returns_at_most_1000_rows_and_marks_truncated(
    _app: Application,
) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    employees(&tenant, 1_005, "Karyawan").await?;
    let operator = operator().await?;
    let session = open(&operator, &tenant, SupportMode::Ro).await?;

    let counted = ask(&session, &operator, "SELECT count(*) AS jumlah FROM hrms.employees").await?;
    assert_eq!(counted.status, StatementStatus::Done);
    let result = executor::result(counted.id, &operator).await?.expect("a result");
    assert_eq!(result.columns, ["jumlah"]);
    assert_eq!(only_value(&result), Some("1005"));
    assert!(!result.truncated);

    let many = ask(
        &session,
        &operator,
        "SELECT id, full_name FROM hrms.employees ORDER BY id",
    )
    .await?;
    assert_eq!(many.status, StatementStatus::Done);
    assert_eq!(many.row_count, Some(1_000));
    assert!(many.truncated);
    assert!(many.duration_ms.is_some());
    assert_eq!(
        many.columns.as_ref().map(|columns| columns.0.clone()),
        Some(vec!["id".to_owned(), "full_name".to_owned()])
    );
    let rows = executor::result(many.id, &operator).await?.expect("a result");
    assert_eq!(rows.rows.len(), 1_000);
    assert!(rows.truncated);
    assert_eq!(rows.rows[0][1].as_deref(), Some("Karyawan 1"));

    // Exactly the limit is not truncated; a result of no rows still has its columns.
    let exactly = ask(
        &session,
        &operator,
        "SELECT id FROM hrms.employees ORDER BY id LIMIT 1000",
    )
    .await?;
    assert!(!exactly.truncated);
    let none = ask(
        &session,
        &operator,
        "SELECT id, status FROM hrms.employees WHERE id < 0",
    )
    .await?;
    assert_eq!(none.status, StatementStatus::Done);
    let empty = executor::result(none.id, &operator).await?.expect("a result");
    assert_eq!(empty.columns, ["id", "status"]);
    assert!(empty.rows.is_empty());

    // A statement ending in a semicolon and a comment still runs, as one read.
    let spelled = ask(&session, &operator, "select 1 as satu; -- selesai").await?;
    assert_eq!(spelled.status, StatementStatus::Done);
    // Unqualified names resolve, because the worker sets the search path itself.
    let unqualified = ask(
        &session,
        &operator,
        "SELECT full_name FROM employees WHERE employee_number = 'Karyawan-7'",
    )
    .await?;
    assert_eq!(unqualified.status, StatementStatus::Done, "{:?}", unqualified.error);
    let set = executor::result(unqualified.id, &operator).await?.expect("a result");
    assert_eq!(only_value(&set), Some("Karyawan 7"));
    let plan = ask(&session, &operator, "EXPLAIN SELECT id FROM hrms.employees").await?;
    assert_eq!(plan.status, StatementStatus::Done, "{:?}", plan.error);
    assert!(
        !executor::result(plan.id, &operator)
            .await?
            .expect("a plan")
            .rows
            .is_empty()
    );

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn a_cell_longer_than_the_limit_is_cut_and_the_rest_of_the_row_is_kept(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    employees(&tenant, 1_005, "Karyawan").await?;
    let operator = operator().await?;
    let session = open(&operator, &tenant, SupportMode::Ro).await?;

    let asked = ask(
        &session,
        &operator,
        "SELECT string_agg(full_name, ',' ORDER BY id) AS semua, count(*) AS jumlah FROM hrms.employees",
    )
    .await?;

    assert_eq!(asked.status, StatementStatus::Done, "{:?}", asked.error);
    let set = executor::result(asked.id, &operator).await?.expect("a result");
    let cell = set.rows[0][0].as_deref().expect("a cell");
    assert_eq!(cell.chars().count(), 4_096);
    assert!(cell.starts_with("Karyawan 1,Karyawan 2,"), "{}", &cell[..40]);
    assert_eq!(set.rows[0][1].as_deref(), Some("1005"));

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn a_sensitive_column_is_a_privilege_error_not_a_fake_mask_for_ro(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    employees(&tenant, 3, "Rahasia").await?;
    let operator = operator().await?;
    let ro = open(&operator, &tenant, SupportMode::Ro).await?;

    for sql in [
        "SELECT email FROM hrms.employees",
        "SELECT * FROM hrms.employees",
        "SELECT count(email) FROM hrms.employees",
        "SELECT id FROM hrms.employees WHERE email LIKE '%rahasia%'",
    ] {
        let statement = ask(&ro, &operator, sql).await?;
        assert_eq!(statement.status, StatementStatus::Error, "{sql}");
        assert!(
            statement
                .error
                .as_deref()
                .is_some_and(|error| error.contains("permission denied")),
            "{sql}: {:?}",
            statement.error
        );
        assert!(executor::result(statement.id, &operator).await?.is_none(), "{sql}");
    }

    let pii = open(&operator, &tenant, SupportMode::Pii).await?;
    let statement = ask(&pii, &operator, "SELECT email FROM hrms.employees ORDER BY id LIMIT 1").await?;
    assert_eq!(statement.status, StatementStatus::Done, "{:?}", statement.error);
    let set = executor::result(statement.id, &operator).await?.expect("a result");
    assert_eq!(only_value(&set), Some("Rahasia.1@rahasia.test"));

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn a_quoted_audit_table_is_refused_by_the_database_privileges(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    let operator = operator().await?;

    for mode in [SupportMode::Ro, SupportMode::Pii] {
        let session = open(&operator, &tenant, mode).await?;
        for sql in [
            r#"SELECT id FROM "hrms"."audit_events""#,
            "SELECT id FROM hrms.AUDIT_EVENTS",
            "SELECT * FROM hrms.audit_corrections",
            "SELECT id FROM hrms.migrations",
            "SELECT * FROM tenancy.tenant_identity",
            "SELECT * FROM core.support_events",
            "SELECT id FROM core.companies",
        ] {
            let statement = ask(&session, &operator, sql).await?;
            // The guard let it pass as a read; the role's privileges did not.
            assert_ne!(statement.status, StatementStatus::Refused, "{sql}");
            assert_eq!(statement.status, StatementStatus::Error, "{sql}");
            assert!(
                statement
                    .error
                    .as_deref()
                    .is_some_and(|error| error.contains("permission denied")),
                "{sql}: {:?}",
                statement.error
            );
        }
    }

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn a_refused_statement_is_logged_and_never_reaches_the_database(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    let operator = operator().await?;
    let session = open(&operator, &tenant, SupportMode::Ro).await?;
    let jobs = queue::fake();

    for (sql, why) in [
        ("DELETE FROM hrms.employees", "hanya boleh membaca"),
        ("SELECT pg_sleep(30)", "daftar yang diizinkan"),
        ("SELECT set_config('role', 'x', true)", "daftar yang diizinkan"),
        ("SELECT 1; SELECT 2", "satu pernyataan"),
        ("SET ROLE postgres", "hanya boleh membaca"),
        ("   ", "Tulis pernyataan"),
    ] {
        let statement = ask(&session, &operator, sql).await?;
        assert_eq!(statement.status, StatementStatus::Refused, "{sql}");
        assert!(statement.is_finished());
        let refusal = statement.refusal.clone().expect("the reason");
        assert!(refusal.contains(why), "{sql}: {refusal}");
        // The reason says what was wrong, not what was typed.
        assert!(
            !refusal.contains("pg_sleep") && !refusal.contains("postgres"),
            "{refusal}"
        );
        assert!(statement.error.is_none() && statement.row_count.is_none() && statement.duration_ms.is_none());
        assert!(executor::result(statement.id, &operator).await?.is_none());
    }

    jobs.assert_not_pushed::<RunSupportStatement>();
    assert_eq!(
        SupportStatement::query()
            .filter(SupportStatement::session_id.eq(session.id))
            .count()
            .await?,
        6,
        "every one of them is on record, whatever came of it"
    );
    // Nothing ran at all, so nothing was written down about reading either.
    assert_eq!(tenant_events(&tenant).await?, format!("opened:{}", session.id));

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn an_error_is_logged_with_its_message_and_no_values(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    employees(&tenant, 2, "Budi Santoso").await?;
    let operator = operator().await?;
    let session = open(&operator, &tenant, SupportMode::Ro).await?;

    let missing = ask(&session, &operator, "SELECT id FROM hrms.tidak_ada").await?;
    assert_eq!(missing.status, StatementStatus::Error);
    assert!(
        missing
            .error
            .as_deref()
            .is_some_and(|error| error.contains("tidak_ada")),
        "{:?}",
        missing.error
    );
    assert!(missing.finished_at.is_some() && missing.duration_ms.is_some());

    // The database would quote the value it could not read as a number.
    let echoed = ask(&session, &operator, "SELECT full_name::int FROM hrms.employees").await?;
    assert_eq!(echoed.status, StatementStatus::Error);
    let error = echoed.error.clone().expect("the error");
    assert!(!error.contains("Budi"), "{error}");
    assert!(!error.is_empty());
    let divided = ask(&session, &operator, "SELECT 1 / (id - id) FROM hrms.employees").await?;
    assert_eq!(divided.status, StatementStatus::Error);
    assert!(divided.error.is_some());

    // The statement the operator typed is kept as typed; what the database held is not kept at all.
    let kept = SupportStatement::find_or_fail(echoed.id).await?;
    assert_eq!(kept.sql, "SELECT full_name::int FROM hrms.employees");

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn an_expired_session_refuses_new_statements(app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    let operator = operator().await?;
    let session = open(&operator, &tenant, SupportMode::Ro).await?;
    assert!(ask(&session, &operator, "SELECT 1").await?.status == StatementStatus::Done);

    // The last second of the hour is still the session's; the second it ends at is not.
    app.travel_to(session.expires_at.minus(1.second()));
    assert_eq!(
        ask(&session, &operator, "SELECT 2").await?.status,
        StatementStatus::Done
    );
    app.travel_to(session.expires_at);
    let late = ask(&session, &operator, "SELECT 3").await?;
    assert_eq!(late.status, StatementStatus::Refused);
    assert!(
        late.refusal
            .as_deref()
            .is_some_and(|reason| reason.contains("berakhir")),
        "{:?}",
        late.refusal
    );
    assert!(executor::result(late.id, &operator).await?.is_none());

    // The sweep closes it and says so on both sides.
    assert_eq!(session::expire_due().await?, 1);
    assert_eq!(session::expire_due().await?, 0);
    let closed = SupportSession::find_or_fail(session.id).await?;
    assert_eq!(closed.closed_by, Some(ClosedBy::Expiry));
    assert!(closed.is_closed());
    assert_eq!(
        tenant_events(&tenant).await?,
        format!("opened:{0},expired:{0}", session.id)
    );

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn a_statement_after_the_session_was_closed_is_refused(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    let operator = operator().await?;
    let session = open(&operator, &tenant, SupportMode::Ro).await?;
    let before = ask(&session, &operator, "SELECT 1").await?;
    assert!(executor::result(before.id, &operator).await?.is_some());

    session::close(&session, ClosedBy::Operator).await?;

    let after = ask(&session, &operator, "SELECT 1").await?;
    assert_eq!(after.status, StatementStatus::Refused);
    assert!(
        after
            .refusal
            .as_deref()
            .is_some_and(|reason| reason.contains("ditutup")),
        "{:?}",
        after.refusal
    );
    // What it had read is gone with it.
    assert!(executor::result(before.id, &operator).await?.is_none());
    // Closing again changes nothing.
    session::close(&session, ClosedBy::Admin).await?;
    assert_eq!(
        SupportSession::find_or_fail(session.id).await?.closed_by,
        Some(ClosedBy::Operator)
    );

    // A statement queued before the close and run after it does not read.
    let jobs = queue::fake();
    let other = open(&operator, &tenant, SupportMode::Ro).await?;
    let queued = ask(&other, &operator, "SELECT 1").await?;
    assert_eq!(queued.status, StatementStatus::Queued);
    jobs.assert_pushed::<RunSupportStatement>();
    session::close(&other, ClosedBy::Operator).await?;
    executor::run(queued.id).await?;
    let ran = SupportStatement::find_or_fail(queued.id).await?;
    assert_eq!(ran.status, StatementStatus::Refused);
    assert!(executor::result(queued.id, &operator).await?.is_none());

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn a_session_reaches_only_its_own_tenants_database(_app: Application) -> laravel::Result<()> {
    let first = tenant_with_hrms("maju-jaya").await?;
    let second = tenant_with_hrms("pt-lain").await?;
    employees(&first, 2, "Pertama").await?;
    employees(&second, 3, "Kedua").await?;
    let operator = operator().await?;

    let in_first = open(&operator, &first, SupportMode::Ro).await?;
    let in_second = open(&operator, &second, SupportMode::Ro).await?;

    let names = |session: SupportSession| {
        let operator = &operator;
        async move {
            let statement = ask(&session, operator, "SELECT full_name FROM hrms.employees ORDER BY id").await?;
            let set = executor::result(statement.id, operator).await?.expect("a result");

            Ok::<_, laravel::Error>(set.rows.into_iter().flatten().flatten().collect::<Vec<_>>())
        }
    };
    assert_eq!(names(in_first.clone()).await?, ["Pertama 1", "Pertama 2"]);
    assert_eq!(names(in_second.clone()).await?, ["Kedua 1", "Kedua 2", "Kedua 3"]);

    // Each session wrote to its own tenant's log and no other.
    assert_eq!(tenant_events(&first).await?, format!("opened:{}", in_first.id));
    assert_eq!(tenant_events(&second).await?, format!("opened:{}", in_second.id));

    // The database name comes from the tenant the session was opened for, never from what is typed.
    let other = ask(
        &in_first,
        &operator,
        &format!("SELECT 1 FROM {}.hrms.employees", second.database_name.clone().unwrap()),
    )
    .await?;
    assert_ne!(other.status, StatementStatus::Done);

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn open_close_and_expiry_each_write_a_tenant_event(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    let operator = operator().await?;

    let closed = open(&operator, &tenant, SupportMode::Ro).await?;
    let expired = open(&operator, &tenant, SupportMode::Pii).await?;
    session::close(&closed, ClosedBy::Operator).await?;
    create!(SupportSession {
        tenant_id: tenant.id,
        operator_id: operator.id,
        ticket: "TKT-OLD",
        reason: "Sesi lama yang terlupa",
        mode: SupportMode::Ro,
        opened_at: laravel::now().minus(3.hours()).timestamp(),
        expires_at: laravel::now().minus(2.hours()).timestamp(),
    })
    .await?;
    assert_eq!(session::expire_due().await?, 1);

    let events = tenant_events(&tenant).await?;
    assert!(
        events.starts_with(&format!(
            "opened:{},opened:{},closed:{}",
            closed.id, expired.id, closed.id
        )),
        "{events}"
    );
    assert!(events.contains("expired:"), "{events}");
    assert_eq!(events.matches("opened").count(), 2);

    // The tenant's own record says who, and for what, and is written by a login that cannot lie.
    let detail = text(
        &inside(&tenant)?,
        format!("SELECT detail || ' / ' || recorded_by FROM core.support_events WHERE kind = 'opened' AND session_id = '{}'", closed.id),
    )
    .await?;
    assert!(
        detail.contains("TKT-100") && detail.contains(&operator.name),
        "{detail}"
    );
    assert!(detail.ends_with("_support_ro_login"), "{detail}");

    // The platform's own record has the same.
    let kinds: Vec<SupportEventKind> = SupportEvent::query()
        .filter(SupportEvent::session_id.eq(closed.id))
        .order_by(SupportEvent::id.asc())
        .pluck(SupportEvent::kind)
        .await?;
    assert_eq!(kinds, [SupportEventKind::Opened, SupportEventKind::Closed]);

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn opening_a_session_needs_a_ticket_a_reason_a_ready_tenant_and_a_support_role(
    _app: Application,
) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    let operator = operator().await?;
    let sessions = || SupportSession::query().count();

    for (ticket, reason) in [("", "Alasan"), ("   ", "Alasan"), ("TKT-1", ""), ("TKT-1", "   ")] {
        let outcome = session::open(&operator, &tenant, ticket, reason, SupportMode::Ro).await;
        assert!(outcome.is_err(), "{ticket:?} {reason:?}");
    }
    assert_eq!(sessions().await?, 0);

    let plain = User::factory().create().await?;
    assert!(open(&plain, &tenant, SupportMode::Ro).await.is_err());
    let suspended = User::factory()
        .support(SupportRole::Operator)
        .suspended()
        .create()
        .await?;
    assert!(open(&suspended, &tenant, SupportMode::Ro).await.is_err());
    let unprepared = create!(Tenant {
        name: "Belum Siap",
        slug: "belum-siap"
    })
    .await?;
    assert!(open(&operator, &unprepared, SupportMode::Ro).await.is_err());
    app_assert_no_sessions(sessions().await?);

    let opened = open(&operator, &tenant, SupportMode::Pii).await?;
    assert_eq!(opened.mode, SupportMode::Pii);
    assert_eq!(opened.ticket, "TKT-100");
    // The end is set by the application's clock; `opened_at` by the database server's, which may differ.
    let minutes = laravel::now().timestamp().diff_in_minutes(&opened.expires_at);
    assert!((59..=60).contains(&minutes), "{minutes}");

    Ok(())
}

fn app_assert_no_sessions(count: u64) {
    assert_eq!(count, 0, "a refused opening leaves no session behind");
}

#[laravel::test(app = app_with_hrms)]
async fn results_are_not_stored_in_the_platform_database(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    employees(&tenant, 1, "Zebra-Unik-Qxz").await?;
    let operator = operator().await?;
    let session = open(&operator, &tenant, SupportMode::Pii).await?;

    let statement = ask(&session, &operator, "SELECT full_name, email FROM hrms.employees").await?;
    assert_eq!(statement.status, StatementStatus::Done);
    let set = executor::result(statement.id, &operator).await?.expect("a result");
    assert_eq!(set.rows[0][0].as_deref(), Some("Zebra-Unik-Qxz 1"));

    // Every table of the platform, as text, holds no trace of what was read.
    let mut found = Vec::new();
    for table in tables_of_the_platform().await? {
        let matches = laravel::db::transaction(async |tx| {
            let count: Option<i64> = tx
                .query(AssertSqlSafe(format!(
                    r#"SELECT count(*) FROM "{table}" AS t WHERE t::text LIKE '%Zebra-Unik-Qxz%'"#
                )))
                .scalar()
                .await?;

            Ok(count.unwrap_or_default())
        })
        .await?;
        if matches > 0 {
            found.push(table);
        }
    }
    assert!(found.is_empty(), "the result is in: {found:?}");
    let kept = SupportStatement::find_or_fail(statement.id).await?;
    assert_eq!(kept.row_count, Some(1));
    assert_eq!(
        kept.columns.map(|columns| columns.0),
        Some(vec!["full_name".to_owned(), "email".to_owned()])
    );

    Ok(())
}

async fn tables_of_the_platform() -> laravel::Result<Vec<String>> {
    let rows =
        laravel::db::query!("SELECT tablename::text FROM pg_tables WHERE schemaname = current_schema() ORDER BY 1")
            .select()
            .await?;

    rows.iter().map(|row| row.try_get::<String>(0)).collect()
}

#[laravel::test(app = app_with_hrms)]
async fn no_credential_or_connection_string_appears_in_results_logs_or_errors(
    _app: Application,
) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    employees(&tenant, 2, "Anggota").await?;
    let operator = operator().await?;
    let session = open(&operator, &tenant, SupportMode::Ro).await?;

    let mut seen = String::new();
    for sql in [
        "SELECT full_name FROM hrms.employees",
        "SELECT email FROM hrms.employees",
        "SELECT id FROM hrms.tidak_ada",
        "SELECT pg_sleep(1)",
        "SELECT * FROM tenancy.tenant_identity",
        "SELECT 1 FROM",
    ] {
        let statement = ask(&session, &operator, sql).await?;
        seen.push_str(&format!(
            "{:?} {:?} {:?}",
            statement.error,
            statement.refusal,
            statement.columns.as_ref().map(|columns| columns.0.clone())
        ));
        if let Some(set) = executor::result(statement.id, &operator).await? {
            seen.push_str(&format!("{:?}", set.rows));
        }
    }
    for event in SupportEvent::query().get().await? {
        seen.push_str(&format!("{:?}", event.detail));
    }
    seen.push_str(
        &text(
            &inside(&tenant)?,
            "SELECT coalesce(string_agg(detail, ' '), '') FROM core.support_events",
        )
        .await?,
    );

    let settings = laravel::config().section::<app::config::tenancy::Tenancy>().clone();
    let secrets = [
        settings.shared_password.clone(),
        app::testing::support_password("ro"),
        app::testing::support_password("pii"),
        app::testing::support_password("rw"),
        "postgres://".to_owned(),
        "postgresql://".to_owned(),
        "TENANCY_".to_owned(),
        "password=".to_owned(),
    ];
    for secret in secrets {
        assert!(
            !seen.contains(&secret),
            "`{secret}` appears in what the operator or the logs hold"
        );
    }

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn a_long_query_is_cut_at_15_seconds_and_logged(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    employees(&tenant, 1_000, "Karyawan").await?;
    let operator = operator().await?;
    let session = open(&operator, &tenant, SupportMode::Ro).await?;

    let started = Instant::now();
    // Counting a trillion combinations: only the timeout stops it, and the guard has no reason to.
    let statement = ask(
        &session,
        &operator,
        "SELECT count(*) FROM hrms.employees a, hrms.employees b, hrms.employees c, hrms.employees d",
    )
    .await?;
    let took = started.elapsed().as_secs_f64();

    assert_eq!(statement.status, StatementStatus::Error);
    assert!(
        statement
            .error
            .as_deref()
            .is_some_and(|error| error.contains("waktu") || error.contains("timeout")),
        "{:?}",
        statement.error
    );
    assert!((14.0..40.0).contains(&took), "{took}");
    let logged = statement.duration_ms.expect("how long it took");
    assert!((14_000..40_000).contains(&logged), "{logged}");
    assert!(executor::result(statement.id, &operator).await?.is_none());

    // The session is still good for the next one.
    assert_eq!(
        ask(&session, &operator, "SELECT 1").await?.status,
        StatementStatus::Done
    );

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn a_statement_waiting_for_a_lock_gives_up_after_5_seconds(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    let operator = operator().await?;
    let session = open(&operator, &tenant, SupportMode::Ro).await?;

    // Somebody holds the table, as a migration would.
    let holder = inside(&tenant)?;
    let mut tx = holder.begin().await?;
    tx.query("LOCK TABLE hrms.employees IN ACCESS EXCLUSIVE MODE")
        .unprepared()
        .await?;

    let started = Instant::now();
    let statement = ask(&session, &operator, "SELECT id FROM hrms.employees").await?;
    let took = started.elapsed().as_secs_f64();
    tx.rollback().await?;

    assert_eq!(statement.status, StatementStatus::Error);
    assert!(
        statement.error.as_deref().is_some_and(|error| error.contains("kunci")),
        "{:?}",
        statement.error
    );
    assert!(
        (4.5..12.0).contains(&took),
        "gave up after {took} seconds, not at the lock timeout"
    );

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn a_pii_statement_is_written_down_before_it_reads_and_a_ro_one_is_not(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    employees(&tenant, 1, "Dibaca").await?;
    let operator = operator().await?;
    let ro = open(&operator, &tenant, SupportMode::Ro).await?;
    let pii = open(&operator, &tenant, SupportMode::Pii).await?;

    ask(&ro, &operator, "SELECT full_name FROM hrms.employees").await?;
    ask(&pii, &operator, "SELECT email FROM hrms.employees").await?;
    let second = ask(&pii, &operator, "SELECT phone FROM hrms.employees").await?;

    let events = tenant_events(&tenant).await?;
    assert_eq!(
        events,
        format!("opened:{},opened:{},unmasked:{1},unmasked:{1}", ro.id, pii.id)
    );
    let unmasked = SupportEvent::query()
        .filter(SupportEvent::kind.eq(SupportEventKind::Unmasked))
        .get()
        .await?;
    assert_eq!(unmasked.len(), 2);
    assert!(unmasked.iter().all(|event| event.session_id == pii.id));
    assert!(unmasked.iter().any(|event| {
        event
            .detail
            .as_deref()
            .is_some_and(|detail| detail.contains(&second.id.to_string()))
    }));

    // If the tenant's log cannot be written, nothing is read.
    let server = inside(&tenant)?;
    // This tenant's own role; a run that was killed leaves others of the same kind behind.
    let pii_role = text(
        &server,
        format!(
            "SELECT rolname FROM pg_roles WHERE rolname LIKE '%\\_t{}\\_support\\_pii'",
            tenant.public_id.to_string().replace('-', "")
        ),
    )
    .await?;
    run(
        &server,
        format!(r#"REVOKE EXECUTE ON FUNCTION core.record_support_event(text, text, text) FROM "{pii_role}""#),
    )
    .await?;
    let blind = ask(&pii, &operator, "SELECT email FROM hrms.employees").await?;
    assert_eq!(blind.status, StatementStatus::Error);
    assert!(executor::result(blind.id, &operator).await?.is_none());
    assert!(
        blind.error.as_deref().is_some_and(|error| error.contains("catatan")),
        "{:?}",
        blind.error
    );

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn a_result_is_readable_only_by_the_operator_of_the_session(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    employees(&tenant, 1, "Pribadi").await?;
    let owner = operator().await?;
    let colleague = operator().await?;
    let session = open(&owner, &tenant, SupportMode::Ro).await?;
    let statement = ask(&session, &owner, "SELECT full_name FROM hrms.employees").await?;

    assert!(executor::result(statement.id, &owner).await?.is_some());
    assert!(executor::result(statement.id, &colleague).await?.is_none());
    let admin = User::factory()
        .with_two_factor("GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ")
        .support(SupportRole::Admin)
        .create()
        .await?;
    assert!(executor::result(statement.id, &admin).await?.is_none());
    assert!(executor::result(statement.id + 1_000, &owner).await?.is_none());

    // Nor can a colleague ask in the owner's session.
    assert!(ask(&session, &colleague, "SELECT 1").await.is_err());
    assert_eq!(
        SupportStatement::query()
            .filter(SupportStatement::session_id.eq(session.id))
            .count()
            .await?,
        1
    );

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn support_revoke_closes_every_open_session_and_ends_what_the_operator_may_do(
    app: Application,
) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    employees(&tenant, 1, "Ditutup").await?;
    let leaving = operator().await?;
    let staying = operator().await?;
    let first = open(&leaving, &tenant, SupportMode::Ro).await?;
    let second = open(&leaving, &tenant, SupportMode::Pii).await?;
    let others = open(&staying, &tenant, SupportMode::Ro).await?;
    let statement = ask(&first, &leaving, "SELECT full_name FROM hrms.employees").await?;
    assert!(executor::result(statement.id, &leaving).await?.is_some());

    app.command(&format!("support:revoke {}", leaving.email))
        .await
        .assert_successful();

    for id in [first.id, second.id] {
        let closed = SupportSession::find_or_fail(id).await?;
        assert_eq!(closed.closed_by, Some(ClosedBy::Admin), "session {id}");
    }
    assert!(!SupportSession::find_or_fail(others.id).await?.is_closed());
    let events = tenant_events(&tenant).await?;
    assert_eq!(events.matches("closed:").count(), 2, "{events}");

    // The operator is no longer one: what it held in hand does not help.
    let revoked = User::find_or_fail(leaving.id).await?;
    assert_eq!(revoked.support_role, None);
    assert!(ask(&first, &leaving, "SELECT 1").await.is_err());
    assert!(ask(&first, &revoked, "SELECT 1").await.is_err());
    assert!(executor::result(statement.id, &leaving).await?.is_none());
    assert!(executor::result(statement.id, &revoked).await?.is_none());
    assert_eq!(ask(&others, &staying, "SELECT 1").await?.status, StatementStatus::Done);

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn a_role_taken_away_while_the_statement_waited_stops_it_and_a_stale_user_is_not_trusted(
    _app: Application,
) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    let operator = operator().await?;
    let session = open(&operator, &tenant, SupportMode::Ro).await?;

    // The caller holds a copy of the user from before the role went; the database is what counts.
    let stale = operator.clone();
    let jobs = queue::fake();
    let queued = ask(&session, &stale, "SELECT 1").await?;
    assert_eq!(queued.status, StatementStatus::Queued);
    jobs.assert_pushed::<RunSupportStatement>();

    let mut current = User::find_or_fail(operator.id).await?;
    laravel::model::update!(current {
        support_role: None::<SupportRole>
    })
    .await?;

    executor::run(queued.id).await?;
    let ran = SupportStatement::find_or_fail(queued.id).await?;
    assert_eq!(ran.status, StatementStatus::Refused);
    assert!(
        ran.refusal.as_deref().is_some_and(|reason| reason.contains("Peran")),
        "{:?}",
        ran.refusal
    );
    assert!(
        ask(&session, &stale, "SELECT 1").await.is_err(),
        "the stale copy still says operator"
    );
    assert!(executor::result(queued.id, &stale).await?.is_none());

    // The same for an account that was suspended, or whose second step was removed.
    let other = operator_for_checks().await?;
    let mine = open(&other, &tenant, SupportMode::Ro).await?;
    let mut account = User::find_or_fail(other.id).await?;
    laravel::model::update!(account {
        suspended_at: Some(laravel::now().timestamp())
    })
    .await?;
    assert!(ask(&mine, &other, "SELECT 1").await.is_err());

    Ok(())
}

async fn operator_for_checks() -> laravel::Result<User> {
    operator().await
}

#[laravel::test(app = app_with_hrms)]
async fn a_tenant_that_is_suspended_cannot_be_read(app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    let operator = operator().await?;
    let session = open(&operator, &tenant, SupportMode::Ro).await?;
    assert_eq!(
        ask(&session, &operator, "SELECT 1").await?.status,
        StatementStatus::Done
    );

    app.command("tenants:suspend maju-jaya").await.assert_successful();

    let refused = ask(&session, &operator, "SELECT 1").await?;
    assert_ne!(refused.status, StatementStatus::Done);
    assert!(
        open(&operator, &Tenant::find_or_fail(tenant.id).await?, SupportMode::Ro)
            .await
            .is_err()
    );

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn the_scheduled_command_closes_a_session_that_ran_out_and_what_it_read_goes_with_it(
    app: Application,
) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    employees(&tenant, 2, "Karyawan").await?;
    let operator = operator().await?;
    let session = open(&operator, &tenant, SupportMode::Ro).await?;
    let read = ask(&session, &operator, "SELECT full_name FROM hrms.employees").await?;
    assert!(executor::result(read.id, &operator).await?.is_some());

    app.travel_to(session.expires_at.minus(1.second()));
    app.command("support:expire-sessions")
        .await
        .assert_successful()
        .assert_output_missing("sesi ditutup karena waktunya habis");
    assert!(!SupportSession::find_or_fail(session.id).await?.is_closed());

    app.travel_to(session.expires_at);
    app.command("support:expire-sessions")
        .await
        .assert_successful()
        .assert_output_contains("1 sesi ditutup karena waktunya habis");

    let closed = SupportSession::find_or_fail(session.id).await?;
    assert_eq!(closed.closed_by, Some(ClosedBy::Expiry));
    assert!(
        executor::result(read.id, &operator).await?.is_none(),
        "what it read is forgotten"
    );
    assert_eq!(
        tenant_events(&tenant).await?,
        format!("opened:{0},expired:{0}", session.id)
    );
    let later = ask(&session, &operator, "SELECT 1").await?;
    assert_eq!(later.status, StatementStatus::Refused);

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn the_scheduler_runs_the_sweeps_of_support_access(app: Application) -> laravel::Result<()> {
    app.command("schedule:list")
        .await
        .assert_successful()
        .assert_output_contains("support:expire-sessions")
        .assert_output_contains("support:digest");

    Ok(())
}

/// S4-F3: a session that has run out is refused new statements at once, and its earlier results are
/// not read either, without waiting for the sweep that closes it, which runs every minute.
#[laravel::test(app = app_with_hrms)]
async fn a_result_cannot_be_read_once_its_session_ran_out_even_before_the_sweep(
    app: Application,
) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    employees(&tenant, 1, "Karyawan").await?;
    let operator = operator().await?;
    let session = open(&operator, &tenant, SupportMode::Ro).await?;
    // Read late in the hour, so that the ten minutes a result is kept for outlast the session.
    app.travel_to(session.expires_at.minus(5.minutes()));
    let read = ask(&session, &operator, "SELECT full_name FROM hrms.employees").await?;
    assert!(executor::result(read.id, &operator).await?.is_some());

    app.travel_to(session.expires_at.minus(1.seconds()));
    assert!(executor::result(read.id, &operator).await?.is_some());

    app.travel_to(session.expires_at);
    assert!(executor::result(read.id, &operator).await?.is_none());
    assert!(!session::is_usable(&SupportSession::find_or_fail(session.id).await?));

    Ok(())
}
