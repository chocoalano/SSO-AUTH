//! Changes to a tenant's data, from the proposal to the commit, against a real server and the real
//! HRMS migrations. What the write role may touch is the database's decision and is tried in
//! `support_provision`; these show that the steps built on it hold: what the dry run leaves
//! behind, what a second person is shown, and that what is committed is what was shown.

use app::actions::tenants;
use app::models::{
    ChangeKind, ChangeStatus, SupportChangeRequest, SupportEvent, SupportEventKind, SupportMode, SupportRole,
    SupportSession, SupportStatement, Tenant, User,
};
use app::tenancy::migrator::TenantMigrations;
use app::tenancy::support::{changes, session};
use app::tenancy::{self};
use laravel::db::AnyConnection;
use laravel::db::sqlx::AssertSqlSafe;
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

async fn member(role: SupportRole) -> laravel::Result<User> {
    let user = User::factory()
        .with_two_factor("GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ")
        .support(role)
        .create()
        .await?;

    User::find_or_fail(user.id).await
}

async fn operator() -> laravel::Result<User> {
    member(SupportRole::Operator).await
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

async fn open(operator: &User, tenant: &Tenant) -> laravel::Result<SupportSession> {
    session::open(
        operator,
        tenant,
        "TKT-200",
        "Memperbaiki nama departemen yang salah ketik",
        SupportMode::Ro,
    )
    .await
}

/// Departments `A`, `B` and `C`, named `Lama A`, `Lama B` and `Lama C`.
async fn departments(tenant: &Tenant) -> laravel::Result<()> {
    run(
        &inside(tenant)?,
        "INSERT INTO hrms.departments (tenant_id, code, name, created_at, updated_at)
         VALUES (1, 'A', 'Lama A', '2026-01-01', '2026-01-01'),
                (1, 'B', 'Lama B', '2026-01-01', '2026-01-01'),
                (1, 'C', 'Lama C', '2026-01-01', '2026-01-01')",
    )
    .await
}

async fn names(tenant: &Tenant) -> laravel::Result<String> {
    text(
        &inside(tenant)?,
        "SELECT coalesce(string_agg(name, ',' ORDER BY code), '') FROM hrms.departments",
    )
    .await
}

async fn positions(tenant: &Tenant, count: u32) -> laravel::Result<()> {
    run(
        &inside(tenant)?,
        format!(
            "INSERT INTO hrms.positions (tenant_id, code, title, level, created_at, updated_at)
             SELECT 1, 'P' || n, 'Jabatan ' || n, 1, '2026-01-01', '2026-01-01' FROM generate_series(1, {count}) AS n"
        ),
    )
    .await
}

async fn positions_after(tenant: &Tenant) -> laravel::Result<()> {
    run(
        &inside(tenant)?,
        "INSERT INTO hrms.positions (tenant_id, code, title, level, created_at, updated_at)
         VALUES (1, 'BARU', 'Jabatan baru', 1, '2026-01-01', '2026-01-01')",
    )
    .await
}

const RENAME: &str = "UPDATE hrms.departments SET name = 'Baru' WHERE code IN ('A', 'B')";

#[laravel::test(app = app_with_hrms)]
async fn a_proposal_is_dry_run_and_rolled_back_so_nothing_changes(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    departments(&tenant).await?;
    let operator = operator().await?;
    let session = open(&operator, &tenant).await?;

    let request = changes::propose(&session, &operator, RENAME).await?;

    assert_eq!(request.status, ChangeStatus::Previewed, "{:?}", request.failure);
    assert_eq!(request.kind, ChangeKind::Update);
    assert_eq!(request.table_name, "departments");
    assert_eq!(request.rows_planned, Some(2));
    assert!(!request.needs_admin);
    assert_eq!(request.proposer_id, operator.id);
    assert_eq!(request.session_id, session.id);
    assert_eq!(request.sql, RENAME);
    let hash = request.preview_hash.clone().expect("a hash");
    assert!(
        hash.len() == 64
            && hash
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
    );
    assert!(request.expires_at > laravel::now().plus(3.hours()).plus(59.minutes()).timestamp());
    assert!(request.expires_at <= laravel::now().plus(4.hours()).timestamp());

    // The rows are as they were, and so is everything the change could have touched on its way.
    assert_eq!(names(&tenant).await?, "Lama A,Lama B,Lama C");
    assert_eq!(
        text(
            &inside(&tenant)?,
            "SELECT count(*)::text FROM core.support_events WHERE kind LIKE 'change%'"
        )
        .await?,
        "0",
        "a rehearsal writes nothing in the tenant"
    );
    let stored = SupportChangeRequest::find_or_fail(request.id).await?;
    assert_eq!(stored.status, ChangeStatus::Previewed);

    // An insert is rehearsed the same way, and leaves no row.
    let insert = changes::propose(
        &session,
        &operator,
        "INSERT INTO hrms.departments (tenant_id, code, name, created_at, updated_at) VALUES (1, 'D', 'Baru D', '2026-01-01', '2026-01-01')",
    )
    .await?;
    assert_eq!(insert.status, ChangeStatus::Previewed, "{:?}", insert.failure);
    assert_eq!((insert.kind, insert.rows_planned), (ChangeKind::Insert, Some(1)));
    assert_eq!(names(&tenant).await?, "Lama A,Lama B,Lama C");

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn the_preview_hash_is_stable_for_the_same_rows_and_differs_when_a_row_differs(
    _app: Application,
) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    departments(&tenant).await?;
    let operator = operator().await?;
    let session = open(&operator, &tenant).await?;

    let first = changes::propose(&session, &operator, RENAME).await?;
    let second = changes::propose(&session, &operator, RENAME).await?;
    assert_eq!(first.preview_hash, second.preview_hash);
    assert!(first.preview_hash.is_some());

    // How the same statement is spelled does not matter; what it does does.
    let spelled = changes::propose(
        &session,
        &operator,
        "update Hrms.Departments set NAME = 'Baru' where code in ('B', 'A')",
    )
    .await?;
    assert_eq!(spelled.preview_hash, first.preview_hash);
    let other_value = changes::propose(
        &session,
        &operator,
        "UPDATE hrms.departments SET name = 'Beda' WHERE code IN ('A', 'B')",
    )
    .await?;
    assert_ne!(other_value.preview_hash, first.preview_hash);
    let other_rows = changes::propose(
        &session,
        &operator,
        "UPDATE hrms.departments SET name = 'Baru' WHERE code IN ('A', 'C')",
    )
    .await?;
    assert_ne!(other_rows.preview_hash, first.preview_hash);

    // A row that is not the same as it was when the first preview was made.
    run(
        &inside(&tenant)?,
        "UPDATE hrms.departments SET archived_at = '2026-06-01' WHERE code = 'B'",
    )
    .await?;
    let changed = changes::propose(&session, &operator, RENAME).await?;
    assert_ne!(changed.preview_hash, first.preview_hash);

    // New rows get ids from a sequence that a rehearsal still uses up; the hash must not follow them.
    let insert = "INSERT INTO hrms.departments (tenant_id, code, name, created_at, updated_at) VALUES (1, 'D', 'Baru D', '2026-01-01', '2026-01-01')";
    let one = changes::propose(&session, &operator, insert).await?;
    let two = changes::propose(&session, &operator, insert).await?;
    assert!(one.preview_hash.is_some());
    assert_eq!(one.preview_hash, two.preview_hash);

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn a_dry_run_that_matches_more_than_10000_rows_is_refused(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    positions(&tenant, 10_001).await?;
    let operator = operator().await?;
    let session = open(&operator, &tenant).await?;

    let request = changes::propose(
        &session,
        &operator,
        "UPDATE hrms.positions SET quota = 5 WHERE tenant_id = 1",
    )
    .await?;

    assert_eq!(request.status, ChangeStatus::Failed);
    assert_eq!(request.failure.as_deref(), Some("terlalu_banyak_baris"));
    assert!(request.preview_hash.is_none());
    assert_eq!(
        text(
            &inside(&tenant)?,
            "SELECT count(*)::text FROM hrms.positions WHERE quota = 5"
        )
        .await?,
        "0"
    );
    assert!(changes::preview(request.id, &operator).await?.is_none());

    // Exactly the limit is a change that can be previewed, and needs an admin.
    let exact = changes::propose(
        &session,
        &operator,
        "UPDATE hrms.positions SET quota = 5 WHERE code <> 'P1'",
    )
    .await?;
    assert_eq!(exact.status, ChangeStatus::Previewed, "{:?}", exact.failure);
    assert_eq!(exact.rows_planned, Some(10_000));
    assert!(exact.needs_admin);

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn more_than_1000_rows_needs_an_admin(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    positions(&tenant, 1_001).await?;
    let operator = operator().await?;
    let session = open(&operator, &tenant).await?;

    let big = changes::propose(
        &session,
        &operator,
        "UPDATE hrms.positions SET quota = 5 WHERE tenant_id = 1",
    )
    .await?;
    assert_eq!(big.status, ChangeStatus::Previewed, "{:?}", big.failure);
    assert_eq!(big.rows_planned, Some(1_001));
    assert!(big.needs_admin);

    let exactly = changes::propose(
        &session,
        &operator,
        "UPDATE hrms.positions SET quota = 5 WHERE code <> 'P1'",
    )
    .await?;
    assert_eq!(exactly.rows_planned, Some(1_000));
    assert!(
        !exactly.needs_admin,
        "a thousand is still within a plain approver's reach"
    );

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn a_change_that_matches_no_row_is_refused(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    departments(&tenant).await?;
    let operator = operator().await?;
    let session = open(&operator, &tenant).await?;

    let request = changes::propose(
        &session,
        &operator,
        "UPDATE hrms.departments SET name = 'X' WHERE code = 'ZZZ'",
    )
    .await?;

    assert_eq!(request.status, ChangeStatus::Failed);
    assert_eq!(request.failure.as_deref(), Some("tanpa_baris"));

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn sensitive_columns_are_never_in_the_preview_only_marked_as_hidden(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    run(
        &inside(&tenant)?,
        "INSERT INTO hrms.employees (tenant_id, employee_number, full_name, email, phone, address, status, created_at, updated_at)
         VALUES (1, 'E-1', 'Budi', 'rahasia-budi@contoh.test', '0812-RAHASIA', 'Jalan Rahasia 9', 'active', '2026-01-01', '2026-01-01')",
    )
    .await?;
    let operator = operator().await?;
    let session = open(&operator, &tenant).await?;

    let request = changes::propose(
        &session,
        &operator,
        "UPDATE hrms.employees SET full_name = 'Budi Santoso' WHERE employee_number = 'E-1'",
    )
    .await?;
    assert_eq!(request.status, ChangeStatus::Previewed, "{:?}", request.failure);

    let preview = changes::preview(request.id, &operator)
        .await?
        .expect("the proposer sees the preview");
    let shown = serde_json::to_string(&preview).unwrap();
    for secret in ["rahasia-budi", "0812-RAHASIA", "Jalan Rahasia"] {
        assert!(!shown.contains(secret), "{secret} is in the preview");
    }
    assert!(
        !preview
            .columns
            .iter()
            .any(|column| ["email", "phone", "address", "birth_date"].contains(&column.as_str()))
    );
    for hidden in ["email", "phone", "address", "birth_date", "gender"] {
        assert!(
            preview.hidden.contains(&hidden.to_owned()),
            "{hidden} is not marked hidden"
        );
    }
    let name = preview
        .columns
        .iter()
        .position(|column| column == "full_name")
        .expect("full_name");
    assert_eq!(preview.before[0][name].as_deref(), Some("Budi"));
    assert_eq!(preview.after[0][name].as_deref(), Some("Budi Santoso"));
    assert_eq!((preview.rows, preview.table.as_str()), (1, "employees"));

    // A statement that would need to read one cannot even be rehearsed, and says so without a value.
    for sql in [
        "UPDATE hrms.employees SET full_name = 'x' WHERE email = 'rahasia-budi@contoh.test'",
        "UPDATE hrms.employees SET full_name = email WHERE employee_number = 'E-1'",
    ] {
        let denied = changes::propose(&session, &operator, sql).await?;
        assert_eq!(denied.status, ChangeStatus::Failed, "{sql}");
        let failure = denied.failure.clone().unwrap_or_default();
        assert!(!failure.contains("rahasia"), "{failure}");
        let events = SupportEvent::query()
            .filter(SupportEvent::change_request_id.eq(denied.id))
            .get()
            .await?;
        assert!(
            events
                .iter()
                .all(|event| !event.detail.clone().unwrap_or_default().contains("rahasia-budi"))
        );
    }
    assert_eq!(
        text(&inside(&tenant)?, "SELECT full_name FROM hrms.employees").await?,
        "Budi"
    );

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn the_preview_is_not_stored_in_the_platform_database(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    run(
        &inside(&tenant)?,
        "INSERT INTO hrms.departments (tenant_id, code, name, created_at, updated_at)
         VALUES (1, 'Z', 'Zebra-Sebelum-Qxz', '2026-01-01', '2026-01-01')",
    )
    .await?;
    let operator = operator().await?;
    let session = open(&operator, &tenant).await?;

    let request = changes::propose(
        &session,
        &operator,
        "UPDATE hrms.departments SET name = 'Sesudah' WHERE code = 'Z'",
    )
    .await?;
    assert_eq!(request.status, ChangeStatus::Previewed, "{:?}", request.failure);
    let preview = changes::preview(request.id, &operator).await?.expect("the preview");
    assert!(serde_json::to_string(&preview).unwrap().contains("Zebra-Sebelum-Qxz"));

    // Nothing of what the rows held is in any table of the platform; only counts and a hash are.
    let mut found = Vec::new();
    for table in tables_of_the_platform().await? {
        let matches = laravel::db::transaction(async |tx| {
            let count: Option<i64> = tx
                .query(AssertSqlSafe(format!(
                    r#"SELECT count(*) FROM "{table}" AS t WHERE t::text LIKE '%Zebra-Sebelum-Qxz%'"#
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
    assert!(found.is_empty(), "the preview is in: {found:?}");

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
async fn the_preview_is_read_only_by_the_proposer_and_approvers(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    departments(&tenant).await?;
    let operator = operator().await?;
    let approver = member(SupportRole::Approver).await?;
    let admin = member(SupportRole::Admin).await?;
    let colleague = self::operator().await?;
    let session = open(&operator, &tenant).await?;
    let request = changes::propose(&session, &operator, RENAME).await?;

    for who in [&operator, &approver, &admin] {
        assert!(changes::preview(request.id, who).await?.is_some());
    }
    assert!(changes::preview(request.id, &colleague).await?.is_none());
    assert!(
        changes::preview(request.id, &User::factory().create().await?)
            .await?
            .is_none()
    );
    assert!(changes::preview(request.id + 9_999, &operator).await?.is_none());
    let mut revoked = member(SupportRole::Approver).await?;
    laravel::model::update!(revoked {
        support_role: None::<SupportRole>
    })
    .await?;
    assert!(changes::preview(request.id, &revoked).await?.is_none());

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn a_proposal_on_a_closed_or_expired_session_is_refused(app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    departments(&tenant).await?;
    let operator = operator().await?;

    let closed = open(&operator, &tenant).await?;
    session::close(&closed, app::models::ClosedBy::Operator).await?;
    assert!(changes::propose(&closed, &operator, RENAME).await.is_err());

    let expiring = open(&operator, &tenant).await?;
    app.travel_to(expiring.expires_at);
    assert!(changes::propose(&expiring, &operator, RENAME).await.is_err());

    assert_eq!(SupportChangeRequest::query().count().await?, 0);
    assert_eq!(names(&tenant).await?, "Lama A,Lama B,Lama C");

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn an_operator_cannot_propose_on_another_operators_session(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    departments(&tenant).await?;
    let mut operator = self::operator().await?;
    let other = self::operator().await?;
    let session = open(&operator, &tenant).await?;

    assert!(changes::propose(&session, &other, RENAME).await.is_err());
    let nobody = User::factory().create().await?;
    assert!(changes::propose(&session, &nobody, RENAME).await.is_err());
    // A role taken away since the page was loaded is not trusted from the copy in hand.
    let stale = operator.clone();
    laravel::model::update!(operator {
        support_role: None::<SupportRole>
    })
    .await?;
    assert!(changes::propose(&session, &stale, RENAME).await.is_err());

    assert_eq!(SupportChangeRequest::query().count().await?, 0);

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn a_statement_that_hits_a_trigger_fails_cleanly_with_no_partial_effect(
    _app: Application,
) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    departments(&tenant).await?;
    let owner = format!(
        "{}_t{}_owner",
        laravel::config().section::<app::config::tenancy::Tenancy>().prefix,
        tenant.public_id.to_string().replace('-', "")
    );
    let building = tenancy::schema_owner(tenant.database_name.as_deref().unwrap(), &owner, "hrms")?;
    // Refuses the second row only, after the first has already been changed by the same statement.
    run(
        &building,
        "CREATE FUNCTION hrms.tolak_b() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN IF NEW.code = 'B' THEN RAISE EXCEPTION 'Departemen B dikunci: rahasia-pemicu'; END IF; RETURN NEW; END $$;
         CREATE TRIGGER tolak_b BEFORE UPDATE ON hrms.departments FOR EACH ROW EXECUTE FUNCTION hrms.tolak_b()",
    )
    .await?;
    let operator = operator().await?;
    let session = open(&operator, &tenant).await?;

    let request = changes::propose(&session, &operator, RENAME).await?;

    assert_eq!(request.status, ChangeStatus::Failed);
    assert_eq!(request.failure.as_deref(), Some("ditolak_database"));
    assert_eq!(names(&tenant).await?, "Lama A,Lama B,Lama C");
    let events = SupportEvent::query()
        .filter(SupportEvent::change_request_id.eq(request.id))
        .get()
        .await?;
    let failed = events
        .iter()
        .find(|event| event.kind == SupportEventKind::ChangeFailed)
        .expect("the failure is logged");
    let detail = failed.detail.clone().unwrap_or_default();
    assert!(detail.contains("menolak"), "{detail}");
    assert!(
        !detail.contains("rahasia-pemicu"),
        "a trigger's own words can hold data: {detail}"
    );

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn the_proposal_and_the_dry_run_are_both_logged(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    departments(&tenant).await?;
    let operator = operator().await?;
    let session = open(&operator, &tenant).await?;

    let request = changes::propose(&session, &operator, RENAME).await?;

    let events = SupportEvent::query()
        .filter(SupportEvent::change_request_id.eq(request.id))
        .order_by(SupportEvent::id.asc())
        .get()
        .await?;
    let kinds: Vec<SupportEventKind> = events.iter().map(|event| event.kind).collect();
    assert_eq!(
        kinds,
        [SupportEventKind::ChangeProposed, SupportEventKind::ChangePreviewed]
    );
    assert!(events.iter().all(|event| event.session_id == session.id));
    let proposed = events[0].detail.clone().unwrap_or_default();
    assert!(
        proposed.contains("departments") && proposed.contains("update"),
        "{proposed}"
    );
    let previewed = events[1].detail.clone().unwrap_or_default();
    assert!(
        previewed.contains("2 baris") && previewed.contains(request.preview_hash.as_deref().unwrap()),
        "{previewed}"
    );

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn a_preview_read_by_someone_other_than_the_proposer_is_logged_every_time(
    _app: Application,
) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    departments(&tenant).await?;
    let operator = operator().await?;
    let approver = member(SupportRole::Approver).await?;
    let admin = member(SupportRole::Admin).await?;
    let colleague = self::operator().await?;
    let session = open(&operator, &tenant).await?;
    let request = changes::propose(&session, &operator, RENAME).await?;
    let seen_by = |events: &[SupportEvent]| -> Vec<String> {
        events
            .iter()
            .filter(|event| event.kind.name() == "preview_seen")
            .map(|event| event.detail.clone().unwrap_or_default())
            .collect()
    };
    let events = || {
        SupportEvent::query()
            .filter(SupportEvent::change_request_id.eq(request.id))
            .order_by(SupportEvent::id.asc())
            .get()
    };

    // Its proposer reads it as much as they like, and someone who may not read it reads nothing.
    assert!(changes::preview(request.id, &operator).await?.is_some());
    assert!(changes::preview(request.id, &colleague).await?.is_none());
    assert!(seen_by(&events().await?).is_empty());

    assert!(changes::preview(request.id, &approver).await?.is_some());
    assert!(changes::preview(request.id, &admin).await?.is_some());
    assert!(changes::preview(request.id, &approver).await?.is_some());

    let events = events().await?;
    let seen = seen_by(&events);
    assert_eq!(seen.len(), 3, "{seen:?}");
    assert!(seen[0].contains(&format!("pengguna {}", approver.id)), "{}", seen[0]);
    assert!(seen[1].contains(&format!("pengguna {}", admin.id)), "{}", seen[1]);
    assert!(events.iter().all(|event| event.session_id == session.id));

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn a_refused_proposal_is_logged_and_makes_no_request(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    departments(&tenant).await?;
    let operator = operator().await?;
    let session = open(&operator, &tenant).await?;

    for (sql, why) in [
        ("UPDATE hrms.departments SET name = 'x'", "WHERE"),
        ("DELETE FROM hrms.departments WHERE code = 'A'", "tidak boleh diubah"),
        (
            "UPDATE hrms.audit_events SET action = 'x' WHERE id = 1",
            "tidak boleh diubah",
        ),
        (
            "UPDATE hrms.employees SET email = 'x' WHERE id = 1",
            "tidak boleh diisi",
        ),
        ("SELECT 1", "hanya boleh"),
    ] {
        let error = changes::propose(&session, &operator, sql).await.expect_err(sql);
        assert!(
            error.to_string().contains(why) || format!("{error:?}").contains(why),
            "{sql}: {error}"
        );
    }

    assert_eq!(SupportChangeRequest::query().count().await?, 0);
    let refused = SupportStatement::query()
        .filter(SupportStatement::session_id.eq(session.id))
        .count()
        .await?;
    assert_eq!(refused, 5, "every refusal is on record");
    assert_eq!(names(&tenant).await?, "Lama A,Lama B,Lama C");

    Ok(())
}

// ---- approval ----

/// A change proposed and previewed, with its proposer's session, ready for a second person.
struct Proposed {
    tenant: Tenant,
    proposer: User,
    session: SupportSession,
    request: SupportChangeRequest,
}

impl Proposed {
    async fn hash(&self) -> String {
        self.request.preview_hash.clone().expect("a hash")
    }

    async fn stored(&self) -> laravel::Result<SupportChangeRequest> {
        SupportChangeRequest::find_or_fail(self.request.id).await
    }
}

async fn proposed(slug: &str) -> laravel::Result<Proposed> {
    let tenant = tenant_with_hrms(slug).await?;
    departments(&tenant).await?;

    propose_on(tenant, RENAME).await
}

async fn propose_on(tenant: Tenant, sql: &str) -> laravel::Result<Proposed> {
    let proposer = operator().await?;
    let session = open(&proposer, &tenant).await?;
    let request = changes::propose(&session, &proposer, sql).await?;
    assert_eq!(request.status, ChangeStatus::Previewed, "{:?}", request.failure);

    Ok(Proposed {
        tenant,
        proposer,
        session,
        request,
    })
}

#[laravel::test(app = app_with_hrms)]
async fn the_proposer_cannot_approve_their_own_change(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    departments(&tenant).await?;
    // Even a proposer who is an approver, and even an admin.
    for role in [SupportRole::Approver, SupportRole::Admin] {
        let proposer = member(role).await?;
        let session = open(&proposer, &tenant).await?;
        let request = changes::propose(&session, &proposer, RENAME).await?;
        let hash = request.preview_hash.clone().unwrap();

        let outcome = changes::approve(request.id, &proposer, &hash).await?;

        assert_eq!(outcome.unwrap_err(), changes::ChangeRefusal::SameAsProposer);
        let turned_down = changes::reject(request.id, &proposer, "salah ketik").await?;
        assert_eq!(turned_down.unwrap_err(), changes::ChangeRefusal::SameAsProposer);
        assert_eq!(
            SupportChangeRequest::find_or_fail(request.id).await?.status,
            ChangeStatus::Previewed
        );
    }
    assert_eq!(names(&tenant).await?, "Lama A,Lama B,Lama C");

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn an_operator_who_is_not_an_approver_cannot_approve(_app: Application) -> laravel::Result<()> {
    let change = proposed("maju-jaya").await?;
    let hash = change.hash().await;
    let colleague = operator().await?;
    let nobody = User::factory().create().await?;
    let without_two_factor = User::factory().support(SupportRole::Approver).create().await?;

    for who in [&colleague, &nobody, &without_two_factor] {
        let outcome = changes::approve(change.request.id, who, &hash).await?;
        assert_eq!(outcome.unwrap_err(), changes::ChangeRefusal::NotAnApprover);
    }
    assert_eq!(change.stored().await?.status, ChangeStatus::Previewed);
    assert_eq!(names(&change.tenant).await?, "Lama A,Lama B,Lama C");

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn more_than_1000_rows_cannot_be_approved_by_a_plain_approver(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    positions(&tenant, 1_001).await?;
    let change = propose_on(tenant, "UPDATE hrms.positions SET quota = 7 WHERE tenant_id = 1").await?;
    assert!(change.request.needs_admin);
    let hash = change.hash().await;
    let approver = member(SupportRole::Approver).await?;
    let admin = member(SupportRole::Admin).await?;

    let outcome = changes::approve(change.request.id, &approver, &hash).await?;
    assert_eq!(outcome.unwrap_err(), changes::ChangeRefusal::NeedsAdmin);
    assert_eq!(
        text(
            &inside(&change.tenant)?,
            "SELECT count(*)::text FROM hrms.positions WHERE quota = 7"
        )
        .await?,
        "0"
    );

    let approved = changes::approve(change.request.id, &admin, &hash)
        .await?
        .expect("an admin may");
    assert_eq!(approved.approver_id, Some(admin.id));
    assert_eq!(change.stored().await?.status, ChangeStatus::Executed);
    assert_eq!(
        text(
            &inside(&change.tenant)?,
            "SELECT count(*)::text FROM hrms.positions WHERE quota = 7"
        )
        .await?,
        "1001"
    );

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn approval_binds_to_the_hash_the_approver_saw(_app: Application) -> laravel::Result<()> {
    let change = proposed("maju-jaya").await?;
    let hash = change.hash().await;
    let approver = member(SupportRole::Approver).await?;

    for seen in [
        "".to_owned(),
        "0".repeat(64),
        hash.to_uppercase(),
        format!("{hash} "),
        hash[..63].to_owned(),
        format!("{hash}0"),
    ] {
        let outcome = changes::approve(change.request.id, &approver, &seen).await?;
        assert_eq!(outcome.unwrap_err(), changes::ChangeRefusal::HashChanged, "{seen:?}");
    }
    assert_eq!(change.stored().await?.status, ChangeStatus::Previewed);
    assert_eq!(names(&change.tenant).await?, "Lama A,Lama B,Lama C");

    changes::approve(change.request.id, &approver, &hash)
        .await?
        .expect("the hash that was shown");
    assert_eq!(names(&change.tenant).await?, "Baru,Baru,Lama C");

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn a_change_whose_preview_is_gone_from_the_cache_cannot_be_approved(_app: Application) -> laravel::Result<()> {
    let change = proposed("maju-jaya").await?;
    let hash = change.hash().await;
    let approver = member(SupportRole::Approver).await?;

    // The cache is evicted or restarted: the approver never saw these rows, whatever hash they carry.
    laravel::cache::forget(&changes::preview_key(change.request.id)).await?;
    let refusal = changes::approve(change.request.id, &approver, &hash)
        .await?
        .expect_err("nothing was shown, so nothing can be agreed to");

    assert_eq!(refusal, changes::ChangeRefusal::PreviewGone);
    assert!(refusal.message().contains("pengusul"), "{}", refusal.message());
    assert!(!refusal.message().to_lowercase().contains("redis"));
    assert_eq!(change.stored().await?.status, ChangeStatus::Previewed);
    assert_eq!(names(&change.tenant).await?, "Lama A,Lama B,Lama C");

    Ok(())
}

#[test]
fn the_words_of_a_failure_tell_the_operator_what_to_do_and_name_no_infrastructure() {
    let words = changes::explain("cache_tidak_aman");

    assert!(words.contains("pengusul"), "{words}");
    assert!(!words.to_lowercase().contains("redis"), "{words}");
}

#[laravel::test(app = app_with_hrms)]
async fn an_approval_after_expiry_or_session_close_is_refused(app: Application) -> laravel::Result<()> {
    let approver = member(SupportRole::Approver).await?;

    let late = proposed("maju-jaya").await?;
    let hash = late.hash().await;
    app.travel_to(late.request.expires_at.minus(1.second()));
    // The session was for an hour; the change is for four, and what it needs is both.
    let outcome = changes::approve(late.request.id, &approver, &hash).await?;
    assert_eq!(outcome.unwrap_err(), changes::ChangeRefusal::SessionNotOpen);
    assert_eq!(late.stored().await?.status, ChangeStatus::Previewed);
    app.travel_to(late.request.expires_at);
    let outcome = changes::approve(late.request.id, &approver, &hash).await?;
    assert_eq!(outcome.unwrap_err(), changes::ChangeRefusal::Expired);
    assert_eq!(late.stored().await?.status, ChangeStatus::Expired);
    assert_eq!(names(&late.tenant).await?, "Lama A,Lama B,Lama C");

    let closed = proposed("pt-lain").await?;
    session::close(&closed.session, app::models::ClosedBy::Operator).await?;
    let outcome = changes::approve(closed.request.id, &approver, &closed.hash().await).await?;
    assert_eq!(outcome.unwrap_err(), changes::ChangeRefusal::SessionNotOpen);
    assert_eq!(closed.stored().await?.status, ChangeStatus::Previewed);
    assert_eq!(names(&closed.tenant).await?, "Lama A,Lama B,Lama C");

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn a_role_revoked_after_the_click_stops_the_execution(_app: Application) -> laravel::Result<()> {
    let change = proposed("maju-jaya").await?;
    let second = proposed("pt-lain").await?;
    let hash = change.hash().await;
    let mut approver = member(SupportRole::Approver).await?;
    let jobs = laravel::queue::fake();

    changes::approve(change.request.id, &approver, &hash)
        .await?
        .expect("approved");
    jobs.assert_pushed::<app::jobs::ExecuteChange>();
    assert_eq!(change.stored().await?.status, ChangeStatus::Approved);

    // Before the worker gets to it, the approver is no longer on the team.
    laravel::model::update!(approver {
        support_role: None::<SupportRole>
    })
    .await?;
    changes::execute(change.request.id).await?;

    let stored = change.stored().await?;
    assert_eq!(stored.status, ChangeStatus::Failed);
    assert_eq!(stored.failure.as_deref(), Some("peran_dicabut"));
    assert_eq!(names(&change.tenant).await?, "Lama A,Lama B,Lama C");

    // The same when it is the proposer who is gone.
    changes::approve(
        second.request.id,
        &member(SupportRole::Approver).await?,
        &second.hash().await,
    )
    .await?
    .expect("approved");
    let mut gone = second.proposer.clone();
    laravel::model::update!(gone {
        support_role: None::<SupportRole>
    })
    .await?;
    changes::execute(second.request.id).await?;
    assert_eq!(second.stored().await?.failure.as_deref(), Some("peran_dicabut"));
    assert_eq!(names(&second.tenant).await?, "Lama A,Lama B,Lama C");

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn double_approval_runs_exactly_one_execution(_app: Application) -> laravel::Result<()> {
    let change = proposed("maju-jaya").await?;
    let hash = change.hash().await;
    let (first, second) = (
        member(SupportRole::Approver).await?,
        member(SupportRole::Approver).await?,
    );
    let jobs = laravel::queue::fake();

    let (a, b) = tokio::join!(
        changes::approve(change.request.id, &first, &hash),
        changes::approve(change.request.id, &second, &hash)
    );
    let (a, b) = (a?, b?);

    assert!(a.is_ok() ^ b.is_ok(), "exactly one approval wins");
    let refused = if a.is_err() { a } else { b };
    assert_eq!(refused.unwrap_err(), changes::ChangeRefusal::AlreadyDecided);
    assert_eq!(jobs.pushed::<app::jobs::ExecuteChange>().len(), 1);

    // A job delivered twice, as queues do, carries it out once.
    changes::execute(change.request.id).await?;
    changes::execute(change.request.id).await?;
    assert_eq!(change.stored().await?.status, ChangeStatus::Executed);
    assert_eq!(
        text(
            &inside(&change.tenant)?,
            "SELECT count(*)::text FROM core.support_events WHERE kind = 'change_committed'"
        )
        .await?,
        "1"
    );
    assert_eq!(
        SupportStatement::query()
            .filter(SupportStatement::change_request_id.eq(change.request.id))
            .count()
            .await?,
        1
    );

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn a_rejection_needs_a_reason_and_is_final(_app: Application) -> laravel::Result<()> {
    let change = proposed("maju-jaya").await?;
    let hash = change.hash().await;
    let approver = member(SupportRole::Approver).await?;

    for reason in ["", "   "] {
        assert!(
            changes::reject(change.request.id, &approver, reason).await.is_err(),
            "{reason:?}"
        );
    }
    assert_eq!(change.stored().await?.status, ChangeStatus::Previewed);
    // The proposer takes a change back by cancelling it, not by turning it down.
    let own = changes::reject(change.request.id, &change.proposer, "salah ketik").await?;
    assert_eq!(own.unwrap_err(), changes::ChangeRefusal::NotAnApprover);
    let plain = changes::reject(change.request.id, &operator().await?, "tidak setuju").await?;
    assert_eq!(plain.unwrap_err(), changes::ChangeRefusal::NotAnApprover);

    let rejected = changes::reject(change.request.id, &approver, "Tiket meminta departemen lain")
        .await?
        .expect("rejected");
    assert_eq!(rejected.status, ChangeStatus::Rejected);
    assert_eq!(rejected.decision_note.as_deref(), Some("Tiket meminta departemen lain"));
    assert_eq!(rejected.approver_id, Some(approver.id));

    let again = changes::reject(change.request.id, &approver, "lagi").await?;
    assert_eq!(again.unwrap_err(), changes::ChangeRefusal::AlreadyDecided);
    let late = changes::approve(change.request.id, &member(SupportRole::Approver).await?, &hash).await?;
    assert_eq!(late.unwrap_err(), changes::ChangeRefusal::AlreadyDecided);
    assert_eq!(change.stored().await?.status, ChangeStatus::Rejected);
    assert_eq!(names(&change.tenant).await?, "Lama A,Lama B,Lama C");

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn a_proposer_can_cancel_a_change_until_it_is_carried_out(_app: Application) -> laravel::Result<()> {
    let change = proposed("maju-jaya").await?;
    let other = operator().await?;

    assert!(
        !changes::cancel(change.request.id, &other).await?,
        "someone else's change"
    );
    assert!(changes::cancel(change.request.id, &change.proposer).await?);
    assert_eq!(change.stored().await?.status, ChangeStatus::Cancelled);
    assert!(!changes::cancel(change.request.id, &change.proposer).await?, "once");
    let approver = member(SupportRole::Approver).await?;
    let late = changes::approve(change.request.id, &approver, &change.hash().await).await?;
    assert_eq!(late.unwrap_err(), changes::ChangeRefusal::AlreadyDecided);

    let done = proposed("pt-lain").await?;
    changes::approve(done.request.id, &approver, &done.hash().await)
        .await?
        .expect("approved");
    assert!(
        !changes::cancel(done.request.id, &done.proposer).await?,
        "what has been carried out stays"
    );
    assert_eq!(done.stored().await?.status, ChangeStatus::Executed);

    Ok(())
}

// ---- execution ----

fn tenancy_prefix() -> String {
    laravel::config()
        .section::<app::config::tenancy::Tenancy>()
        .prefix
        .clone()
}

async fn tenant_events(tenant: &Tenant) -> laravel::Result<String> {
    text(
        &inside(tenant)?,
        "SELECT coalesce(string_agg(recorded_by || '|' || kind || '|' || session_id || '|' || coalesce(detail, ''), E'\\n' ORDER BY id), '')
         FROM core.support_events WHERE kind LIKE 'change%'",
    )
    .await
}

#[laravel::test(app = app_with_hrms)]
async fn a_matching_hash_commits_and_the_rows_are_changed(_app: Application) -> laravel::Result<()> {
    let change = proposed("maju-jaya").await?;
    let approver = member(SupportRole::Approver).await?;

    let approved = changes::approve(change.request.id, &approver, &change.hash().await)
        .await?
        .expect("approved");
    assert_eq!(approved.approver_id, Some(approver.id));

    let done = change.stored().await?;
    assert_eq!(done.status, ChangeStatus::Executed, "{:?}", done.failure);
    assert!(done.executed_at.is_some() && done.decided_at.is_some());
    assert_eq!(done.failure, None);
    assert_eq!(names(&change.tenant).await?, "Baru,Baru,Lama C");

    // It is on record as a statement that ran, with how many rows and for how long, never the rows.
    let statements = SupportStatement::query()
        .filter(SupportStatement::change_request_id.eq(change.request.id))
        .get()
        .await?;
    assert_eq!(statements.len(), 1);
    assert_eq!(statements[0].status, app::models::StatementStatus::Done);
    assert_eq!(statements[0].row_count, Some(2));
    assert_eq!(statements[0].sql, RENAME);
    assert_eq!(statements[0].session_id, change.session.id);
    assert!(statements[0].duration_ms.is_some() && statements[0].finished_at.is_some());
    let events = SupportEvent::query()
        .filter(SupportEvent::change_request_id.eq(change.request.id))
        .order_by(SupportEvent::id.asc())
        .get()
        .await?;
    let kinds: Vec<SupportEventKind> = events.iter().map(|event| event.kind).collect();
    assert_eq!(
        kinds,
        [
            SupportEventKind::ChangeProposed,
            SupportEventKind::ChangePreviewed,
            SupportEventKind::ChangeApproved,
            SupportEventKind::ChangeCommitted
        ]
    );

    // An insert goes the same way.
    let insert = propose_on(
        change.tenant.clone(),
        "INSERT INTO hrms.departments (tenant_id, code, name, created_at, updated_at) VALUES (1, 'D', 'Baru D', '2026-01-01', '2026-01-01')",
    )
    .await?;
    changes::approve(insert.request.id, &approver, &insert.hash().await)
        .await?
        .expect("approved");
    assert_eq!(insert.stored().await?.status, ChangeStatus::Executed);
    assert_eq!(names(&change.tenant).await?, "Baru,Baru,Lama C,Baru D");

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn a_row_changed_by_someone_else_after_the_preview_aborts_with_no_effect(
    _app: Application,
) -> laravel::Result<()> {
    let change = proposed("maju-jaya").await?;
    let approver = member(SupportRole::Approver).await?;
    // The application itself, or another person, moves a row the change is about.
    run(
        &inside(&change.tenant)?,
        "UPDATE hrms.departments SET archived_at = '2026-06-01' WHERE code = 'B'",
    )
    .await?;

    let outcome = changes::approve(change.request.id, &approver, &change.hash().await).await?;
    assert!(outcome.is_ok(), "the approval itself was in order");

    let stored = change.stored().await?;
    assert_eq!(stored.status, ChangeStatus::Failed);
    assert_eq!(stored.failure.as_deref(), Some("hasil_berbeda"));
    assert_eq!(names(&change.tenant).await?, "Lama A,Lama B,Lama C");
    assert_eq!(
        text(
            &inside(&change.tenant)?,
            "SELECT archived_at::date::text FROM hrms.departments WHERE code = 'B'"
        )
        .await?,
        "2026-06-01",
        "what the other change did is left as it was"
    );

    // A change in how many rows it would touch is as much a difference as a change in what they hold.
    let more_tenant = tenant_with_hrms("pt-lain").await?;
    positions(&more_tenant, 2).await?;
    let more = propose_on(more_tenant, "UPDATE hrms.positions SET quota = 3 WHERE level = 1").await?;
    assert_eq!(more.request.rows_planned, Some(2));
    positions_after(&more.tenant).await?;
    changes::approve(more.request.id, &approver, &more.hash().await)
        .await?
        .expect("approved");
    assert_eq!(more.stored().await?.failure.as_deref(), Some("hasil_berbeda"));
    assert_eq!(
        text(
            &inside(&more.tenant)?,
            "SELECT count(*)::text FROM hrms.positions WHERE quota = 3"
        )
        .await?,
        "0"
    );

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn a_timeout_or_lock_wait_rolls_back_and_marks_failed(_app: Application) -> laravel::Result<()> {
    let approver = member(SupportRole::Approver).await?;

    // Another transaction holds a row the change needs, and does not let go: five seconds, then it gives up.
    let blocked = proposed("maju-jaya").await?;
    let holder = inside(&blocked.tenant)?;
    let mut holding = holder.begin().await?;
    holding
        .query("UPDATE hrms.departments SET name = name WHERE code = 'B'")
        .statement()
        .await?;
    changes::approve(blocked.request.id, &approver, &blocked.hash().await)
        .await?
        .expect("approved");
    holding.rollback().await?;
    let stored = blocked.stored().await?;
    assert_eq!(stored.status, ChangeStatus::Failed);
    assert_eq!(stored.failure.as_deref(), Some("kunci"), "{:?}", stored.failure);
    assert_eq!(names(&blocked.tenant).await?, "Lama A,Lama B,Lama C");

    // A change that takes longer than fifteen seconds, here by a trigger that waits.
    let slow = proposed("pt-lain").await?;
    let owner = format!(
        "{}_t{}_owner",
        tenancy_prefix(),
        slow.tenant.public_id.to_string().replace('-', "")
    );
    let building = tenancy::schema_owner(slow.tenant.database_name.as_deref().unwrap(), &owner, "hrms")?;
    run(
        &building,
        "CREATE FUNCTION hrms.lambat() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN PERFORM pg_sleep(30); RETURN NEW; END $$;
         CREATE TRIGGER lambat BEFORE UPDATE ON hrms.departments FOR EACH ROW EXECUTE FUNCTION hrms.lambat()",
    )
    .await?;
    changes::approve(slow.request.id, &approver, &slow.hash().await)
        .await?
        .expect("approved");
    let stored = slow.stored().await?;
    assert_eq!(stored.status, ChangeStatus::Failed);
    assert_eq!(stored.failure.as_deref(), Some("waktu_habis"), "{:?}", stored.failure);
    assert_eq!(names(&slow.tenant).await?, "Lama A,Lama B,Lama C");

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn the_tenant_gets_a_committed_event_and_a_failed_event_on_failure(_app: Application) -> laravel::Result<()> {
    let approver = member(SupportRole::Approver).await?;

    let good = proposed("maju-jaya").await?;
    changes::approve(good.request.id, &approver, &good.hash().await)
        .await?
        .expect("approved");
    let kept = tenant_events(&good.tenant).await?;
    let lines: Vec<&str> = kept.lines().collect();
    assert_eq!(lines.len(), 1, "{kept}");
    let rw_login = app::testing::support_login(&tenancy_prefix(), "rw");
    let (login, rest) = lines[0].split_once('|').unwrap();
    // The entry names the login that wrote it, which is the write login and nobody else.
    assert_eq!(login, rw_login);
    assert!(
        rest.starts_with(&format!("change_committed|{}|", good.session.id)),
        "{rest}"
    );
    for part in ["TKT-200", "departments", "update", "2 baris", &good.hash().await] {
        assert!(rest.contains(part), "{part} missing: {rest}");
    }

    let bad = proposed("pt-lain").await?;
    run(
        &inside(&bad.tenant)?,
        "UPDATE hrms.departments SET archived_at = '2026-06-01' WHERE code = 'A'",
    )
    .await?;
    changes::approve(bad.request.id, &approver, &bad.hash().await)
        .await?
        .expect("approved");
    let kept = tenant_events(&bad.tenant).await?;
    assert!(
        kept.contains("change_failed") && !kept.contains("change_committed"),
        "{kept}"
    );
    assert!(kept.contains("hasil_berbeda") || kept.contains("berbeda"), "{kept}");
    assert!(kept.starts_with(&rw_login), "{kept}");

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn execution_uses_the_rw_login_only(_app: Application) -> laravel::Result<()> {
    let change = proposed("maju-jaya").await?;
    let approver = member(SupportRole::Approver).await?;

    changes::approve(change.request.id, &approver, &change.hash().await)
        .await?
        .expect("approved");

    assert_eq!(change.stored().await?.status, ChangeStatus::Executed);
    let entry = tenant_events(&change.tenant).await?;
    assert!(
        entry.starts_with(&app::testing::support_login(&tenancy_prefix(), "rw")),
        "{entry}"
    );

    Ok(())
}

fn app_without_a_write_login() -> Application {
    app::testing::configure()
        .with_services(|app| {
            app.instance(TenantMigrations::bundled());
        })
        .with_config(|config, _| {
            config.section_mut::<app::config::tenancy::Tenancy>().support_rw_url = None;
        })
        .create()
}

#[laravel::test(app = app_without_a_write_login)]
async fn without_the_write_login_a_change_fails_before_anything_is_touched(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    departments(&tenant).await?;
    let operator = operator().await?;
    let session = open(&operator, &tenant).await?;

    let request = changes::propose(&session, &operator, RENAME).await?;

    assert_eq!(request.status, ChangeStatus::Failed);
    assert_eq!(request.failure.as_deref(), Some("tanpa_login_tulis"));
    assert_eq!(names(&tenant).await?, "Lama A,Lama B,Lama C");

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn one_tenants_change_is_carried_out_on_that_tenant_alone(_app: Application) -> laravel::Result<()> {
    let first = proposed("maju-jaya").await?;
    let other_tenant = tenant_with_hrms("pt-lain").await?;
    departments(&other_tenant).await?;
    let approver = member(SupportRole::Approver).await?;

    changes::approve(first.request.id, &approver, &first.hash().await)
        .await?
        .expect("approved");

    assert_eq!(names(&first.tenant).await?, "Baru,Baru,Lama C");
    assert_eq!(
        names(&other_tenant).await?,
        "Lama A,Lama B,Lama C",
        "ids overlap between tenants, and nothing crossed"
    );
    assert_eq!(tenant_events(&other_tenant).await?, "");
    assert!(
        tenant_events(&first.tenant)
            .await?
            .contains(&first.session.id.to_string())
    );

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn no_credential_or_connection_string_appears_anywhere(_app: Application) -> laravel::Result<()> {
    let approver = member(SupportRole::Approver).await?;
    let mut seen = String::new();

    for (slug, tamper) in [("maju-jaya", false), ("pt-lain", true)] {
        let change = proposed(slug).await?;
        if tamper {
            run(
                &inside(&change.tenant)?,
                "UPDATE hrms.departments SET archived_at = '2026-06-01' WHERE code = 'A'",
            )
            .await?;
        }
        changes::approve(change.request.id, &approver, &change.hash().await)
            .await?
            .expect("approved");
        seen.push_str(&format!("{:?}", change.stored().await?));
        seen.push_str(&tenant_events(&change.tenant).await?);
        for event in SupportEvent::query().get().await? {
            seen.push_str(&format!("{:?}", event.detail));
        }
        for statement in SupportStatement::query().get().await? {
            seen.push_str(&format!("{:?}{:?}", statement.error, statement.refusal));
        }
    }
    let settings = laravel::config().section::<app::config::tenancy::Tenancy>().clone();
    for secret in [
        settings.shared_password.clone(),
        app::testing::support_password("ro"),
        app::testing::support_password("pii"),
        app::testing::support_password("rw"),
        "postgres://".to_owned(),
        "postgresql://".to_owned(),
        "TENANCY_".to_owned(),
        "password=".to_owned(),
    ] {
        assert!(
            !seen.contains(&secret),
            "`{secret}` appears in what the operator or the logs hold"
        );
    }

    Ok(())
}
