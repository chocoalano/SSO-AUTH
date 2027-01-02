use app::actions::tenants;
use app::models::{ApplicationStatus, Tenant, TenantStatus, User};
use app::tenancy::{self, migrator, migrator::TenantMigrations, provisioner};
use laravel::db;
use laravel::queue;
use laravel::testing::prelude::*;

async fn tenant_named(slug: &str) -> laravel::Result<(User, Tenant)> {
    let user = User::factory().create().await?;
    let tenant = tenants::create(&user, slug, slug).await?;

    Ok((user, Tenant::find_or_fail(tenant.id).await?))
}

/// Runs SQL in the tenant's database as one of its runtime roles, outside the test's transaction.
async fn as_role(tenant: &Tenant, capability: &str, sql: &'static str) -> laravel::Result<()> {
    let connection = tenancy::unpooled(tenant, capability).await?;
    connection.query(sql).unprepared().await?;

    Ok(())
}

#[laravel::test]
async fn a_new_tenant_gets_its_own_database(app: Application) -> laravel::Result<()> {
    let (_, tenant) = tenant_named("maju-jaya").await?;

    assert_eq!(tenant.status, TenantStatus::Active);
    assert!(tenant.database_name.as_deref().unwrap().contains("_tenant_"));
    as_role(&tenant, "core", "SELECT id, code, name FROM companies").await?;

    // The registry never holds a usable password.
    app.assert_database_count("tenant_database_roles", 1).await;

    Ok(())
}

#[laravel::test]
async fn runtime_roles_are_confined_to_their_own_domain(_app: Application) -> laravel::Result<()> {
    let (_, tenant) = tenant_named("maju-jaya").await?;
    let (_, other) = tenant_named("pt-lain").await?;
    tenants::activate(&tenant, "hrms").await?;

    let _ = as_role(&tenant, "hrms", "CREATE TABLE hrms.percobaan (id int)")
        .await
        .expect_err("only the owner role changes schemas");
    // HRMS reads the companies every application shares, and nothing else of the core schema.
    as_role(&tenant, "hrms", "SELECT * FROM core.companies").await?;
    for statement in [
        "UPDATE core.companies SET name = 'x'",
        "DELETE FROM core.companies",
        "SELECT migration FROM core.migrations",
    ] {
        let _ = as_role(&tenant, "hrms", statement)
            .await
            .expect_err("core belongs to the core role");
    }
    let _ = as_role(&tenant, "core", "CREATE TABLE percobaan (id int)")
        .await
        .expect_err("runtime roles can't create tables");
    let _ = as_role(&tenant, "core", "DELETE FROM companies")
        .await
        .expect_err("companies are archived, never deleted");
    for capability in ["core", "hrms"] {
        as_role(&tenant, capability, "SELECT migration FROM migrations").await?;
        let _ = as_role(&tenant, capability, "DELETE FROM migrations")
            .await
            .expect_err("a runtime role only reads which migrations ran");
    }

    let intruder = tenancy::unpooled_to(&tenant, "core", other.database_name.as_deref().unwrap()).await?;
    let _ = intruder
        .query("SELECT 1")
        .unprepared()
        .await
        .expect_err("one tenant's role can't connect to another tenant's database");

    Ok(())
}

#[laravel::test]
async fn companies_live_in_the_tenants_database(app: Application) -> laravel::Result<()> {
    let (user, tenant) = tenant_named("maju-jaya").await?;
    let (_, other) = tenant_named("pt-lain").await?;

    app.post("/t/maju-jaya/companies")
        .acting_as(&user)
        .form([("code", "mj"), ("name", "PT Maju Jaya")])
        .await
        .assert_redirect();

    app.assert_database_has("companies", json!({ "code": "MJ" }))
        .connection(tenancy::connection(&tenant, "core").await?)
        .await;
    app.assert_database_count("companies", 0)
        .connection(tenancy::connection(&other, "core").await?)
        .await;
    // The central table from before databases were separated stays empty.
    app.assert_database_count("companies", 0).await;

    Ok(())
}

#[laravel::test]
async fn companies_created_before_the_split_are_moved_over(app: Application) -> laravel::Result<()> {
    let jobs = queue::fake();
    let (_, tenant) = tenant_named("maju-jaya").await?;
    let tenant_id = tenant.id;
    db::query!(
        "INSERT INTO companies (tenant_id, code, name, created_at, updated_at) VALUES ({tenant_id}, 'LM', 'PT Lama', now(), now())"
    )
    .insert()
    .await?;
    drop(jobs);

    provisioner::reconcile(tenant.id).await?;
    provisioner::reconcile(tenant.id).await?;

    let tenant = Tenant::find_or_fail(tenant.id).await?;
    app.assert_database_count("companies", 1)
        .connection(tenancy::connection(&tenant, "core").await?)
        .await;

    Ok(())
}

#[laravel::test]
async fn an_unprovisioned_tenant_fails_closed(app: Application) -> laravel::Result<()> {
    let _jobs = queue::fake();
    let (user, tenant) = tenant_named("maju-jaya").await?;

    assert_eq!(tenant.status, TenantStatus::Requested);
    assert!(tenancy::connection(&tenant, "core").await.is_err());

    app.get("/t/maju-jaya/companies").acting_as(&user).await.assert_ok();
    app.post("/t/maju-jaya/companies")
        .acting_as(&user)
        .form([("code", "MJ"), ("name", "PT Maju Jaya")])
        .from("/t/maju-jaya/companies")
        .await
        .assert_redirect_back_with_errors(&["tenant"]);

    Ok(())
}

#[laravel::test]
async fn a_failed_provisioning_stays_inactive_and_can_be_retried(app: Application) -> laravel::Result<()> {
    let jobs = queue::fake();
    let (user, tenant) = tenant_named("maju-jaya").await?;
    tenants::activate(&tenant, "hrms").await?;
    db::table("tenants")
        .filter(db::col("id").eq(tenant.id))
        .update(db::values! { database_name: "nama tidak sah" })
        .await?;
    drop(jobs);

    provisioner::reconcile(tenant.id).await?;

    let failed = Tenant::find_or_fail(tenant.id).await?;
    assert_eq!(failed.status, TenantStatus::Failed);
    assert!(
        !failed.provisioning_error.unwrap().contains("nama tidak sah"),
        "the message is for users"
    );
    app.assert_database_missing("tenant_applications", json!({ "status": "active" }))
        .await;

    db::table("tenants")
        .filter(db::col("id").eq(tenant.id))
        .update(db::values! { database_name: None::<String> })
        .await?;
    app.post("/t/maju-jaya/provisioning")
        .acting_as(&user)
        .await
        .assert_redirect();

    assert_eq!(Tenant::find_or_fail(tenant.id).await?.status, TenantStatus::Active);
    app.assert_database_has("tenant_applications", json!({ "app_code": "HRMS", "status": "active" }))
        .await;

    Ok(())
}

#[laravel::test]
async fn disabling_an_application_closes_its_role_and_keeps_its_data(app: Application) -> laravel::Result<()> {
    let (_, tenant) = tenant_named("maju-jaya").await?;
    tenants::activate(&tenant, "hrms").await?;
    app.assert_database_has(
        "tenant_applications",
        json!({ "app_code": "HRMS", "status": ApplicationStatus::Active }),
    )
    .await;
    as_role(&tenant, "hrms", "SELECT current_schema").await?;

    tenants::deactivate(&tenant, "hrms").await?;

    let _ = as_role(&tenant, "hrms", "SELECT 1")
        .await
        .expect_err("the role can no longer sign in");
    let schema = tenancy::unpooled(&tenant, "core").await?;
    let count: Option<i64> = schema
        .query("SELECT count(*) FROM pg_namespace WHERE nspname = 'hrms'")
        .scalar()
        .await?;
    assert_eq!(count, Some(1));

    tenants::activate(&tenant, "hrms").await?;
    as_role(&tenant, "hrms", "SELECT 1").await?;

    Ok(())
}

#[laravel::test]
async fn a_suspended_tenant_is_closed_but_keeps_everything(app: Application) -> laravel::Result<()> {
    let (user, tenant) = tenant_named("maju-jaya").await?;

    app.command("tenants:suspend maju-jaya").await.assert_successful();

    app.get("/t/maju-jaya").acting_as(&user).await.assert_forbidden();
    let _ = as_role(&tenant, "core", "SELECT 1")
        .await
        .expect_err("the role can no longer sign in");

    app.command("tenants:resume maju-jaya").await.assert_successful();

    app.get("/t/maju-jaya").acting_as(&user).await.assert_ok();
    as_role(&tenant, "core", "SELECT 1").await?;

    Ok(())
}

#[laravel::test]
async fn tenant_migrations_stop_at_a_failure_and_resume_safely(_app: Application) -> laravel::Result<()> {
    let (_, tenant) = tenant_named("maju-jaya").await?;
    let broken = db::migrations!("tests/fixtures/stops/broken");
    let fixed = db::migrations!("tests/fixtures/stops/fixed");

    let _ = migrator::run(&tenant, "core", &broken)
        .await
        .expect_err("the second migration is broken");
    as_role(&tenant, "core", "SELECT angka FROM satu").await?;
    let _ = as_role(&tenant, "core", "SELECT angka FROM dua")
        .await
        .expect_err("a migration is all or nothing");

    migrator::run(&tenant, "core", &fixed).await?;
    migrator::run(&tenant, "core", &fixed).await?;
    as_role(&tenant, "core", "SELECT angka FROM dua").await?;

    Ok(())
}

#[laravel::test]
async fn the_bundled_migrations_build_a_tenant(app: Application) -> laravel::Result<()> {
    app.swap(TenantMigrations::bundled());
    let (_, tenant) = tenant_named("maju-jaya").await?;
    tenants::activate(&tenant, "hrms").await?;

    as_role(&tenant, "core", "SELECT company_id FROM branches").await?;
    as_role(&tenant, "hrms", "SELECT nik_index FROM employee_identities").await?;
    as_role(
        &tenant,
        "hrms",
        "SELECT actor_sub, causation_id, correlation_id FROM audit_events",
    )
    .await?;
    as_role(&tenant, "hrms", "SELECT sub FROM employee_access").await?;
    as_role(&tenant, "hrms", "SELECT team_id FROM model_has_permissions").await?;
    as_role(&tenant, "hrms", "SELECT published_at FROM outbox_events").await?;
    let _ = as_role(&tenant, "hrms", "TRUNCATE audit_events")
        .await
        .expect_err("the audit trail only grows");

    Ok(())
}

#[laravel::test]
async fn a_backup_restores_into_a_separate_database(_app: Application) -> laravel::Result<()> {
    let (_, tenant) = tenant_named("maju-jaya").await?;
    as_role(
        &tenant,
        "core",
        "INSERT INTO companies (code, name, created_at, updated_at) VALUES ('MJ', 'PT Maju Jaya', now(), now())",
    )
    .await?;

    let backup = tenancy::backup::create(&tenant).await?;
    let file = std::fs::read(&backup)?;
    assert!(
        !file.windows(12).any(|bytes| bytes == b"PT Maju Jaya"),
        "backups are encrypted"
    );

    let restored = tenancy::backup::restore(&backup).await?;
    std::fs::remove_file(&backup)?;

    assert_ne!(Some(&restored), tenant.database_name.as_ref());
    let name: Option<String> = tenancy::admin(Some(&restored))?
        .query("SELECT name FROM core.companies")
        .scalar()
        .await?;
    assert_eq!(name.as_deref(), Some("PT Maju Jaya"));
    // The copy still says whose data it holds, so it can't be taken for another tenant's.
    let owner: Option<String> = tenancy::admin(Some(&restored))?
        .query("SELECT tenant_id::text FROM tenancy.tenant_identity")
        .scalar()
        .await?;
    assert_eq!(owner, Some(tenant.public_id.to_string()));

    Ok(())
}

#[laravel::test]
async fn the_account_database_is_backed_up_too(_app: Application) -> laravel::Result<()> {
    // The backup is of the database `DATABASE_URL` names, the one the accounts are in, and not of
    // the numbered copy a test works in. What it must do is bring that schema back whole, so the
    // copy restored is compared with it, and not with tables some other database may not have.
    let source = url::Url::parse(
        &laravel::config()
            .section::<app::config::tenancy::Tenancy>()
            .database_url
            .clone()
            .or_abort(500)?,
    )?
    .path()
    .trim_start_matches('/')
    .to_owned();
    let backup = tenancy::backup::create_central().await?;
    let restored = tenancy::backup::restore(&backup).await?;
    assert_ne!(restored, source, "the restore is into a database of its own");

    // The test's own rows live in an open transaction, so only the schema can be looked for.
    let tables_of = async |database: &str| -> laravel::Result<Option<String>> {
        tenancy::admin(Some(database))?
            .query(
                "SELECT string_agg(table_schema || '.' || table_name, ',' ORDER BY table_schema, table_name)
                 FROM information_schema.tables
                 WHERE table_schema NOT IN ('pg_catalog', 'information_schema')",
            )
            .scalar()
            .await
    };
    let (original, brought_back) = (tables_of(&source).await?, tables_of(&restored).await?);

    assert!(
        original.as_deref().is_some_and(|tables| !tables.is_empty()),
        "the source has tables"
    );
    assert_eq!(brought_back, original);

    Ok(())
}

#[laravel::test]
async fn an_operator_can_activate_an_application_from_the_terminal(app: Application) -> laravel::Result<()> {
    let (owner, tenant) = tenant_named("maju-jaya").await?;

    app.command("tenants:activate maju-jaya hrms").await.assert_successful();

    assert!(!tenants::granting(owner.id, "HRMS").await?.is_empty());
    as_role(&tenant, "hrms", "SELECT 1").await?;
    app.assert_database_has("audit_events", json!({ "action": "application_activated" }))
        .await;

    app.command("tenants:activate maju-jaya tidak-ada")
        .await
        .assert_failed();
    app.command("tenants:activate tidak-ada hrms").await.assert_failed();

    Ok(())
}

#[laravel::test]
async fn one_failed_backup_does_not_stop_the_others(app: Application) -> laravel::Result<()> {
    let (_, mut broken) = tenant_named("maju-jaya").await?;
    let (_, healthy) = tenant_named("sentosa").await?;
    laravel::model::update!(broken {
        database_name: "tidak_ada_database_ini"
    })
    .await?;

    app.command("tenants:backup")
        .await
        .assert_failed()
        .assert_error_output_contains("maju-jaya")
        .assert_output_contains(healthy.database_name.as_deref().unwrap());

    Ok(())
}
