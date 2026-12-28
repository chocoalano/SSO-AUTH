//! What PostgreSQL itself refuses between tenants and between applications. Run against a server
//! that checks passwords (`scram-sha-256`), or the password assertions prove nothing.

use app::actions::tenants;
use app::config::tenancy::Tenancy;
use app::models::{ApplicationStatus, Tenant, TenantApplication, TenantDatabaseRole, User};
use app::tenancy::migrator::TenantMigrations;
use app::tenancy::{self, provisioner};
use app::testing::SHARED_PASSWORD;
use laravel::config::database::ConnectionConfig;
use laravel::db::sqlx::AssertSqlSafe;
use laravel::db::{self, AnyConnection};
use laravel::testing::prelude::*;
use url::Url;

async fn tenant_with(slug: &str, apps: &[&str]) -> laravel::Result<Tenant> {
    let user = User::factory().create().await?;
    let tenant = tenants::create(&user, slug, slug).await?;
    for app in apps {
        tenants::activate(&tenant, app).await?;
    }

    Tenant::find_or_fail(tenant.id).await
}

async fn username(tenant: &Tenant, capability: &str) -> laravel::Result<String> {
    let query = TenantDatabaseRole::tenant_id.eq(tenant.id) & TenantDatabaseRole::capability.eq(capability);

    Ok(TenantDatabaseRole::first_where(query).await?.unwrap().username)
}

fn database(tenant: &Tenant) -> String {
    tenant.database_name.clone().unwrap()
}

/// The server the tests run on, signed in to `database` as `user`.
fn sign_in(user: &str, password: &str, database: &str) -> laravel::Result<AnyConnection> {
    let mut url = Url::parse(&laravel::config().section::<Tenancy>().database_url.clone().unwrap())?;
    url.set_username(user).unwrap();
    url.set_password(Some(password)).unwrap();
    url.set_path(database);

    db::manager().connect(
        ConnectionConfig::new(url.as_str())
            .max_connections(1)
            .acquire_timeout(5.seconds()),
    )
}

async fn run(connection: &AnyConnection, sql: String) -> laravel::Result<()> {
    connection.query(AssertSqlSafe(sql)).unprepared().await?;

    Ok(())
}

async fn count(connection: &AnyConnection, sql: String) -> laravel::Result<i64> {
    let count: Option<i64> = connection.query(AssertSqlSafe(sql)).scalar().await?;

    Ok(count.unwrap_or_default())
}

async fn text(connection: &AnyConnection, sql: &'static str) -> laravel::Result<Option<String>> {
    connection.query(sql).scalar().await
}

#[laravel::test]
async fn every_tenant_has_its_own_role_and_all_share_one_password(_app: Application) -> laravel::Result<()> {
    let first = tenant_with("maju-jaya", &["hrms"]).await?;
    let second = tenant_with("pt-lain", &["hrms"]).await?;
    let (a, b) = (username(&first, "hrms").await?, username(&second, "hrms").await?);
    assert_ne!(a, b);

    let own = sign_in(&a, SHARED_PASSWORD, &database(&first))?;
    assert_eq!(text(&own, "SELECT current_user::text").await?, Some(a.clone()));
    assert_eq!(
        text(&own, "SELECT current_schema()::text").await?.as_deref(),
        Some("hrms")
    );

    let _ = run(
        &sign_in(&a, "salah-sama-sekali-salah-1", &database(&first))?,
        "SELECT 1".to_owned(),
    )
    .await
    .expect_err("the server checks passwords");
    for (user, other) in [(&a, &second), (&b, &first)] {
        let error = run(
            &sign_in(user, SHARED_PASSWORD, &database(other))?,
            "SELECT 1".to_owned(),
        )
        .await
        .expect_err("a role opens only its own tenant's database");
        assert!(
            format!("{error:?}").contains("permission denied for database"),
            "{error:?}"
        );
    }

    // The limit of one shared password, stated rather than hidden: whoever knows it and another
    // tenant's role name signs in as that role. Roles keep tenants apart, the password doesn't.
    run(
        &sign_in(&b, SHARED_PASSWORD, &database(&second))?,
        "SELECT 1".to_owned(),
    )
    .await?;

    let central = Url::parse(&laravel::config().section::<Tenancy>().database_url.clone().unwrap())?;
    let error = run(
        &sign_in(&a, SHARED_PASSWORD, central.path().trim_start_matches('/'))?,
        "SELECT 1".to_owned(),
    )
    .await
    .expect_err("a tenant role never opens the central database");
    assert!(
        format!("{error:?}").contains("permission denied for database"),
        "{error:?}"
    );

    Ok(())
}

#[laravel::test]
async fn runtime_roles_have_no_administrative_power(_app: Application) -> laravel::Result<()> {
    let first = tenant_with("maju-jaya", &["hrms"]).await?;
    let second = tenant_with("pt-lain", &["hrms"]).await?;
    let (a, b) = (username(&first, "hrms").await?, username(&second, "hrms").await?);
    let own = sign_in(&a, SHARED_PASSWORD, &database(&first))?;

    for sql in [
        format!(r#"SET ROLE "{b}""#),
        "CREATE DATABASE percobaan".to_owned(),
        "CREATE ROLE percobaan".to_owned(),
        format!(r#"GRANT "{b}" TO "{a}""#),
        "CREATE TABLE hrms.percobaan (id int)".to_owned(),
        "CREATE TEMPORARY TABLE percobaan (id int)".to_owned(),
        "ALTER SCHEMA hrms OWNER TO CURRENT_USER".to_owned(),
        "UPDATE tenancy.tenant_identity SET tenant_id = gen_random_uuid()".to_owned(),
        "DELETE FROM tenancy.tenant_identity".to_owned(),
        "DELETE FROM hrms.migrations".to_owned(),
    ] {
        let _ = run(&own, sql.clone()).await.expect_err(&sql);
    }

    assert_eq!(
        count(
            &own,
            "SELECT count(*) FROM pg_roles WHERE rolname = current_user
             AND (rolsuper OR rolcreatedb OR rolcreaterole OR rolreplication OR rolbypassrls)"
                .to_owned()
        )
        .await?,
        0
    );
    assert_eq!(
        count(
            &own,
            "SELECT count(*) FROM pg_auth_members WHERE member = current_user::regrole".to_owned()
        )
        .await?,
        0
    );

    Ok(())
}

#[laravel::test]
async fn an_application_reads_only_its_own_schema(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with("maju-jaya", &["hrms", "fatms"]).await?;
    let hrms = sign_in(&username(&tenant, "hrms").await?, SHARED_PASSWORD, &database(&tenant))?;
    let fatms = sign_in(&username(&tenant, "fatms").await?, SHARED_PASSWORD, &database(&tenant))?;

    run(&hrms, "INSERT INTO hrms.people (name) VALUES ('Sari')".to_owned()).await?;
    run(&fatms, "INSERT INTO fatms.ledgers (name) VALUES ('Kas')".to_owned()).await?;

    for (connection, sql) in [
        (&hrms, "SELECT * FROM fatms.ledgers"),
        (&hrms, "INSERT INTO fatms.ledgers (name) VALUES ('x')"),
        (&fatms, "SELECT * FROM hrms.people"),
        (&fatms, "DELETE FROM hrms.people"),
    ] {
        let _ = run(connection, sql.to_owned()).await.expect_err(sql);
    }

    Ok(())
}

#[laravel::test]
async fn hrms_reads_companies_and_branches_and_changes_neither(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with("maju-jaya", &["hrms", "fatms"]).await?;
    let hrms = sign_in(&username(&tenant, "hrms").await?, SHARED_PASSWORD, &database(&tenant))?;
    let fatms = sign_in(&username(&tenant, "fatms").await?, SHARED_PASSWORD, &database(&tenant))?;

    run(
        &hrms,
        "SELECT id, code, name, archived_at FROM core.companies".to_owned(),
    )
    .await?;
    run(&hrms, "SELECT id, company_id, name FROM core.branches".to_owned()).await?;
    for sql in [
        "INSERT INTO core.companies (code, name, created_at, updated_at) VALUES ('X', 'X', now(), now())",
        "UPDATE core.branches SET name = 'x'",
        "DELETE FROM core.branches",
        "SELECT * FROM core.migrations",
    ] {
        let _ = run(&hrms, sql.to_owned()).await.expect_err(sql);
    }
    let _ = run(&fatms, "SELECT * FROM core.companies".to_owned())
        .await
        .expect_err("an application the platform did not name");

    Ok(())
}

#[laravel::test]
async fn a_database_says_whose_it_is_and_a_stranger_is_not_adopted(app: Application) -> laravel::Result<()> {
    let first = tenant_with("maju-jaya", &["hrms"]).await?;
    let own = sign_in(&username(&first, "hrms").await?, SHARED_PASSWORD, &database(&first))?;
    assert_eq!(
        text(&own, "SELECT tenant_id::text FROM tenancy.tenant_identity").await?,
        Some(first.public_id.to_string())
    );

    // Another tenant's marker means this is not the tenant's database: nothing more is done to it.
    let inside = tenancy::admin(Some(&database(&first)))?;
    run(
        &inside,
        "UPDATE tenancy.tenant_identity SET tenant_id = gen_random_uuid()".to_owned(),
    )
    .await?;
    provisioner::reconcile(first.id).await?;
    let failed = Tenant::find_or_fail(first.id).await?;
    assert!(failed.provisioning_error.is_some());

    // A database that lost its marker while holding tables needs an operator to say it is theirs.
    run(&inside, "DELETE FROM tenancy.tenant_identity".to_owned()).await?;
    provisioner::reconcile(first.id).await?;
    assert!(Tenant::find_or_fail(first.id).await?.provisioning_error.is_some());
    assert_eq!(
        count(&inside, "SELECT count(*) FROM tenancy.tenant_identity".to_owned()).await?,
        0
    );

    app.command("tenants:adopt maju-jaya").await.assert_successful();
    assert_eq!(Tenant::find_or_fail(first.id).await?.provisioning_error, None);
    assert_eq!(
        text(&own, "SELECT tenant_id::text FROM tenancy.tenant_identity").await?,
        Some(first.public_id.to_string())
    );

    Ok(())
}

#[laravel::test]
async fn a_later_migration_reaches_active_applications_and_a_broken_one_loses_nothing(
    app: Application,
) -> laravel::Result<()> {
    let tenant = tenant_with("maju-jaya", &["hrms"]).await?;
    let hrms = sign_in(&username(&tenant, "hrms").await?, SHARED_PASSWORD, &database(&tenant))?;
    run(&hrms, "INSERT INTO people (name) VALUES ('Sari')".to_owned()).await?;
    let people = || db::migrations!("tests/fixtures/apps/HRMS/database/tenant");
    let mut later = people();
    later.add(db::migrations!("tests/fixtures/later"));

    app.swap(TenantMigrations::bundled().with("hrms", later.clone()));
    app.command("tenants:migrate maju-jaya").await.assert_successful();
    run(&hrms, "INSERT INTO posts DEFAULT VALUES".to_owned()).await?;

    later.add(db::migrations!("tests/fixtures/broken"));
    app.swap(TenantMigrations::bundled().with("hrms", later));
    app.command("tenants:migrate maju-jaya").await.assert_failed();

    assert_eq!(count(&hrms, "SELECT count(*) FROM people".to_owned()).await?, 1);
    assert_eq!(count(&hrms, "SELECT count(*) FROM posts".to_owned()).await?, 1);
    let _ = run(&hrms, "SELECT * FROM half".to_owned())
        .await
        .expect_err("a migration is all or nothing");
    let row = TenantApplication::first_where(TenantApplication::tenant_id.eq(tenant.id))
        .await?
        .unwrap();
    assert_eq!(row.status, ApplicationStatus::Active);

    Ok(())
}

#[laravel::test]
async fn provisioning_twice_at_once_makes_nothing_twice(app: Application) -> laravel::Result<()> {
    let tenant = tenant_with("maju-jaya", &["hrms"]).await?;

    let (one, two) = tokio::join!(provisioner::reconcile(tenant.id), provisioner::reconcile(tenant.id));
    one?;
    two?;

    app.assert_database_count("tenant_database_roles", 2).await;
    assert_eq!(Tenant::find_or_fail(tenant.id).await?.provisioning_error, None);

    Ok(())
}

#[laravel::test]
async fn the_registry_stores_no_password(_app: Application) -> laravel::Result<()> {
    tenant_with("maju-jaya", &["hrms"]).await?;

    let row: Option<String> =
        db::query!("SELECT row_to_json(tenant_database_roles)::text FROM tenant_database_roles LIMIT 1")
            .scalar()
            .await?;
    let row = row.unwrap();
    assert!(
        !row.contains("secret") && !row.contains("password") && !row.contains(SHARED_PASSWORD),
        "{row}"
    );

    Ok(())
}

#[laravel::test]
async fn the_privilege_audit_notices_a_grant_that_crosses_tenants(app: Application) -> laravel::Result<()> {
    let first = tenant_with("maju-jaya", &["hrms"]).await?;
    let second = tenant_with("pt-lain", &["hrms"]).await?;
    app.command("tenants:audit-privileges").await.assert_successful();

    let server = tenancy::admin(None)?;
    run(
        &server,
        format!(
            r#"GRANT CONNECT ON DATABASE "{}" TO "{}""#,
            database(&second),
            username(&first, "hrms").await?
        ),
    )
    .await?;
    app.command("tenants:audit-privileges").await.assert_failed();

    Ok(())
}

#[laravel::test]
async fn the_privilege_audit_notices_more_than_reading_in_the_core_schema(app: Application) -> laravel::Result<()> {
    let tenant = tenant_with("maju-jaya", &["hrms"]).await?;
    app.command("tenants:audit-privileges").await.assert_successful();
    let inside = tenancy::admin(Some(&database(&tenant)))?;
    let hrms = username(&tenant, "hrms").await?;

    for (grant, revoke) in [
        (
            "GRANT UPDATE ON core.branches TO",
            "REVOKE UPDATE ON core.branches FROM",
        ),
        (
            "GRANT SELECT ON core.migrations TO",
            "REVOKE SELECT ON core.migrations FROM",
        ),
    ] {
        run(&inside, format!(r#"{grant} "{hrms}""#)).await?;
        app.command("tenants:audit-privileges").await.assert_failed();
        run(&inside, format!(r#"{revoke} "{hrms}""#)).await?;
    }
    app.command("tenants:audit-privileges").await.assert_successful();

    Ok(())
}

#[laravel::test]
async fn rotating_the_shared_password_changes_every_role_and_ends_old_sessions(
    app: Application,
) -> laravel::Result<()> {
    const PREVIOUS: &str = "the-previous-shared-password-0000";
    let first = tenant_with("maju-jaya", &["hrms"]).await?;
    let second = tenant_with("pt-lain", &["hrms"]).await?;
    let server = tenancy::admin(None)?;

    // What the roles still hold after the setting changed.
    let mut open = Vec::new();
    for tenant in [&first, &second] {
        let role = username(tenant, "hrms").await?;
        run(&server, format!(r#"ALTER ROLE "{role}" PASSWORD '{PREVIOUS}'"#)).await?;
        let session = sign_in(&role, PREVIOUS, &database(tenant))?;
        run(&session, "SELECT 1".to_owned()).await?;
        open.push((tenant, role, session));
    }

    app.command("tenants:rotate-shared-password").await.assert_successful();

    for (tenant, role, session) in &open {
        let _ = run(session, "SELECT 1".to_owned())
            .await
            .expect_err("a session opened with the previous password is ended");
        let _ = run(&sign_in(role, PREVIOUS, &database(tenant))?, "SELECT 1".to_owned())
            .await
            .expect_err("the previous password opens nothing");
        run(
            &sign_in(role, SHARED_PASSWORD, &database(tenant))?,
            "SELECT 1".to_owned(),
        )
        .await?;
    }

    Ok(())
}

#[laravel::test]
async fn a_weak_shared_password_stops_the_application(_app: Application) {
    for value in ["short-password", "p@ss/word?sslmode=disable&x=1-long-enough"] {
        let application = app::testing::configure()
            .with_env("TENANCY_SHARED_PASSWORD", value)
            .create();
        let refused = application.boot().await;

        let error = format!("{:?}", refused.expect_err("the application must not start"));
        assert!(error.contains("TENANCY_SHARED_PASSWORD"), "{error}");
        assert!(!error.contains(value), "the value is not repeated");
    }
}

#[laravel::test]
async fn suspending_a_tenant_ends_its_open_sessions(app: Application) -> laravel::Result<()> {
    let tenant = tenant_with("maju-jaya", &["hrms"]).await?;
    let role = username(&tenant, "hrms").await?;
    let session = sign_in(&role, SHARED_PASSWORD, &database(&tenant))?;
    run(&session, "SELECT 1".to_owned()).await?;

    app.command("tenants:suspend maju-jaya").await.assert_successful();

    let _ = run(&session, "SELECT 1".to_owned())
        .await
        .expect_err("the open session is ended and no new one starts");

    Ok(())
}
