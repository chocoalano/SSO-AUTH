//! Makes the database server match what the central database asks for.
//!
//! Every step is safe to repeat, so running it again is how a failed or interrupted run resumes.

use laravel::cache;
use laravel::db::sqlx::AssertSqlSafe;
use laravel::db::{self, AnyConnection};
use laravel::model::{create, update};
use laravel::prelude::*;

use crate::models::{ApplicationStatus, BusinessApp, Tenant, TenantApplication, TenantDatabaseRole, TenantStatus};
use crate::support::catalog::Catalog;
use crate::tenancy::migrator::TenantMigrations;
use crate::tenancy::{self, CORE, OWNER, TenancyError, audit, credentials, migrator, support};

pub async fn reconcile(tenant_id: u64) -> laravel::Result<()> {
    let tenant = Tenant::find_or_fail(tenant_id).await?;

    cache::lock(&format!("tenancy:{}", tenant.public_id), 5.minutes())?
        .block(30.seconds())
        .get(async || {
            let mut tenant = Tenant::find_or_fail(tenant_id).await?;

            if tenant.status != TenantStatus::Suspended && provision_tenant(&mut tenant).await? {
                provision_applications(&tenant).await?;
                provision_support(&mut tenant).await?;
            }

            apply_logins(&tenant).await
        })
        .await
}

/// Returns whether the tenant's database is ready.
async fn provision_tenant(tenant: &mut Tenant) -> laravel::Result<bool> {
    let was_active = tenant.status == TenantStatus::Active;

    if !was_active {
        update!(tenant {
            status: TenantStatus::Provisioning,
            provisioning_error: None,
        })
        .await?;
    }

    match build_database(tenant).await {
        Ok(()) => {
            update!(tenant {
                status: TenantStatus::Active,
                provisioning_step: None,
                provisioning_error: None,
            })
            .await?;

            Ok(true)
        }
        Err(error) => {
            laravel::report(error);
            let step = tenant.provisioning_step.clone().unwrap_or_default();
            let message = format!("Gagal pada langkah \"{step}\". Rinciannya ada di log server.");
            // A tenant already in use isn't taken offline by a failed repair.
            let status = if was_active {
                TenantStatus::Active
            } else {
                TenantStatus::Failed
            };
            update!(tenant {
                status: status,
                provisioning_error: Some(message),
            })
            .await?;
            update!(TenantApplication::query().filter(
                TenantApplication::tenant_id.eq(tenant.id)
                    & TenantApplication::status.eq(ApplicationStatus::Provisioning)
            ) {
                status: ApplicationStatus::Failed,
                error: Some("Database tenant belum siap.".to_owned()),
            })
            .await?;

            Ok(false)
        }
    }
}

/// Support access follows the applications' columns, so it is prepared after them. A failure here
/// takes nothing offline: it is reported, and shows as the tenant's error until the next run.
async fn provision_support(tenant: &mut Tenant) -> laravel::Result<()> {
    if let Err(error) = support::provision(tenant).await {
        laravel::report(error);
        update!(tenant {
            provisioning_error: Some("Gagal menyiapkan akses dukungan. Rinciannya ada di log server.".to_owned()),
        })
        .await?;
    }

    Ok(())
}

async fn step(tenant: &mut Tenant, name: &str) -> laravel::Result<()> {
    update!(tenant {
        provisioning_step: Some(name.to_owned())
    })
    .await
}

async fn build_database(tenant: &mut Tenant) -> laravel::Result<()> {
    step(tenant, "membuat database").await?;
    close_central_database().await?;

    if tenant.database_name.is_none() {
        let name = tenancy::new_database_name(tenant)?;
        update!(tenant {
            database_name: Some(name)
        })
        .await?;
    }

    let database = tenancy::database_of(tenant)?;
    let owner = tenancy::role_name(tenant, OWNER)?;
    let server = tenancy::admin(None)?;

    if !exists(&server, "SELECT count(*) FROM pg_roles WHERE rolname = $1", &owner).await? {
        execute(&server, format!(r#"CREATE ROLE "{owner}" NOLOGIN"#)).await?;
    }
    execute(&server, format!(r#"GRANT "{owner}" TO CURRENT_USER"#)).await?;

    if !exists(
        &server,
        "SELECT count(*) FROM pg_database WHERE datname = $1",
        &database,
    )
    .await?
    {
        execute(&server, format!(r#"CREATE DATABASE "{database}" OWNER "{owner}""#)).await?;
    }
    execute(&server, format!(r#"REVOKE ALL ON DATABASE "{database}" FROM PUBLIC"#)).await?;

    step(tenant, "memeriksa identitas database").await?;
    let inside = tenancy::admin(Some(&database))?;
    mark_identity(tenant, &inside).await?;

    step(tenant, "menyiapkan skema").await?;
    execute(&inside, "REVOKE ALL ON SCHEMA public FROM PUBLIC".to_owned()).await?;
    execute(
        &inside,
        format!(r#"CREATE SCHEMA IF NOT EXISTS {CORE} AUTHORIZATION "{owner}""#),
    )
    .await?;

    step(tenant, "menjalankan migrasi").await?;
    migrate(tenant, CORE).await?;

    step(tenant, "mengatur hak akses").await?;
    // Companies are archived rather than deleted, so the role isn't allowed to delete.
    grant_role(tenant, &inside, CORE, "SELECT, INSERT, UPDATE").await?;

    step(tenant, "memindahkan data lama").await?;
    import_central_companies(tenant, &inside).await?;

    step(tenant, "memeriksa database").await?;
    tenancy::unpooled(tenant, CORE)
        .await?
        .query("SELECT id, code FROM companies LIMIT 1")
        .unprepared()
        .await?;

    Ok(())
}

/// Creates the role for one schema, or repairs its password and grants.
async fn grant_role(
    tenant: &Tenant,
    inside: &AnyConnection,
    capability: &str,
    table_privileges: &str,
) -> laravel::Result<()> {
    let database = tenancy::database_of(tenant)?;
    let owner = tenancy::role_name(tenant, OWNER)?;
    let username = tenancy::role_name(tenant, capability)?;
    let schema = tenancy::identifier(capability.to_owned())?;
    let query = TenantDatabaseRole::tenant_id.eq(tenant.id) & TenantDatabaseRole::capability.eq(capability);
    if TenantDatabaseRole::first_where(query).await?.is_none() {
        create!(TenantDatabaseRole {
            tenant_id: tenant.id,
            capability: capability,
            username: username.clone(),
        })
        .await?;
    }

    if !exists(inside, "SELECT count(*) FROM pg_roles WHERE rolname = $1", &username).await? {
        execute(
            inside,
            format!(
                r#"CREATE ROLE "{username}" NOINHERIT NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS"#
            ),
        )
        .await?;
    }
    let verifier = credentials::scram_verifier(&credentials::runtime_password()?)?;

    for statement in [
        // Ending a role's sessions, on suspension or rotation, takes membership of the role when the
        // provisioner is not a superuser.
        format!(r#"GRANT "{username}" TO CURRENT_USER"#),
        format!(r#"ALTER ROLE "{username}" LOGIN NOINHERIT NOCREATEDB NOCREATEROLE PASSWORD '{verifier}'"#),
        format!(r#"GRANT CONNECT ON DATABASE "{database}" TO "{username}""#),
        format!(r#"ALTER ROLE "{username}" IN DATABASE "{database}" SET search_path TO "{schema}""#),
        format!(r#"GRANT USAGE ON SCHEMA "{schema}" TO "{username}""#),
        format!(r#"GRANT USAGE ON SCHEMA tenancy TO "{username}""#),
        format!(r#"GRANT SELECT ON tenancy.tenant_identity TO "{username}""#),
        format!(r#"GRANT {table_privileges} ON ALL TABLES IN SCHEMA "{schema}" TO "{username}""#),
        format!(r#"GRANT USAGE, SELECT ON ALL SEQUENCES IN SCHEMA "{schema}" TO "{username}""#),
        // Which migrations ran is for the provisioner to write.
        format!(
            r#"DO $$ BEGIN IF to_regclass('"{schema}".migrations') IS NOT NULL THEN
                REVOKE INSERT, UPDATE, DELETE ON "{schema}".migrations FROM "{username}"; END IF; END $$"#
        ),
        format!(
            r#"ALTER DEFAULT PRIVILEGES FOR ROLE "{owner}" IN SCHEMA "{schema}" GRANT {table_privileges} ON TABLES TO "{username}""#
        ),
        format!(
            r#"ALTER DEFAULT PRIVILEGES FOR ROLE "{owner}" IN SCHEMA "{schema}" GRANT USAGE, SELECT ON SEQUENCES TO "{username}""#
        ),
        // The record of what support staff did is written by the support executor alone, and the
        // grants above reach every table of the core schema.
        format!(
            r#"DO $$ BEGIN IF to_regclass('core.support_events') IS NOT NULL THEN
                REVOKE ALL ON core.support_events, core.support_events_id_seq FROM "{username}"; END IF; END $$"#
        ),
    ] {
        execute(inside, statement).await?;
    }

    Ok(())
}

/// Writes in the database whose it is, before anything else is put there, and refuses a database
/// that says otherwise. Only the provisioner can write the marker; runtime roles read it.
async fn mark_identity(tenant: &Tenant, inside: &AnyConnection) -> laravel::Result<()> {
    let database = tenancy::database_of(tenant)?;
    create_identity_table(inside).await?;

    match marked_as(inside).await? {
        Some(owner) if owner == tenant.public_id.to_string() => Ok(()),
        Some(_) => Err(TenancyError::IdentityMismatch(database).into()),
        None => {
            let tables: Option<i64> = inside
                .query(
                    "SELECT count(*) FROM information_schema.tables
                     WHERE table_schema NOT IN ('pg_catalog', 'information_schema', 'tenancy')",
                )
                .scalar()
                .await?;
            if tables.unwrap_or_default() > 0 {
                return Err(TenancyError::Unmarked(database).into());
            }

            write_identity(tenant, inside).await
        }
    }
}

async fn create_identity_table(inside: &AnyConnection) -> laravel::Result<()> {
    for statement in [
        "CREATE SCHEMA IF NOT EXISTS tenancy",
        "REVOKE ALL ON SCHEMA tenancy FROM PUBLIC",
        "CREATE TABLE IF NOT EXISTS tenancy.tenant_identity (
            tenant_id uuid PRIMARY KEY,
            database_id uuid NOT NULL DEFAULT gen_random_uuid(),
            identity_version integer NOT NULL DEFAULT 1,
            created_at timestamptz NOT NULL DEFAULT now()
        )",
        "CREATE UNIQUE INDEX IF NOT EXISTS tenant_identity_one_row ON tenancy.tenant_identity ((true))",
    ] {
        execute(inside, statement.to_owned()).await?;
    }

    Ok(())
}

async fn marked_as(inside: &AnyConnection) -> laravel::Result<Option<String>> {
    inside
        .query("SELECT tenant_id::text FROM tenancy.tenant_identity")
        .scalar()
        .await
}

async fn write_identity(tenant: &Tenant, inside: &AnyConnection) -> laravel::Result<()> {
    inside
        .query("INSERT INTO tenancy.tenant_identity (tenant_id) VALUES ($1::uuid) ON CONFLICT DO NOTHING")
        .bind(tenant.public_id.to_string())
        .statement()
        .await?;

    Ok(())
}

/// Takes a database without a marker as the tenant's own, on an operator's word. It must be the
/// database the registry names, owned by the tenant's owner role.
pub async fn adopt(tenant: &Tenant) -> laravel::Result<()> {
    let database = tenancy::database_of(tenant)?;
    let owner = tenancy::role_name(tenant, OWNER)?;
    let owned: Option<i64> = tenancy::admin(None)?
        .query("SELECT count(*) FROM pg_database WHERE datname = $1 AND pg_get_userbyid(datdba) = $2")
        .bind(database.clone())
        .bind(owner)
        .scalar()
        .await?;
    if owned != Some(1) {
        return Err(TenancyError::IdentityMismatch(database).into());
    }

    let inside = tenancy::admin(Some(&database))?;
    create_identity_table(&inside).await?;
    match marked_as(&inside).await? {
        Some(marked) if marked != tenant.public_id.to_string() => {
            return Err(TenancyError::IdentityMismatch(database).into());
        }
        _ => write_identity(tenant, &inside).await?,
    }

    reconcile(tenant.id).await
}

/// Tenant roles live on the same server as the account database and must not even open it.
/// PostgreSQL lets everyone connect to a database unless that is taken away.
async fn close_central_database() -> laravel::Result<()> {
    let Some(url) = tenancy::settings().database_url else {
        return Ok(());
    };
    let user = url::Url::parse(&url)?.username().to_owned();
    let database = audit::central_database()?;
    if database.is_empty() || database.contains('"') || user.contains('"') {
        return Err(TenancyError::InvalidName(database).into());
    }

    let server = tenancy::admin(None)?;
    if !open_to_all(&server, &database).await? {
        return Ok(());
    }

    // Two provisioners changing the same grants at once would make one of them fail.
    execute(
        &server,
        "SELECT pg_advisory_lock(hashtext('esas.central_grants'))".to_owned(),
    )
    .await?;
    let closed = async {
        if !user.is_empty() {
            execute(
                &server,
                format!(r#"GRANT CONNECT, TEMPORARY ON DATABASE "{database}" TO "{user}""#),
            )
            .await?;
        }
        execute(
            &server,
            format!(r#"REVOKE CONNECT, TEMPORARY ON DATABASE "{database}" FROM PUBLIC"#),
        )
        .await
    }
    .await;
    execute(
        &server,
        "SELECT pg_advisory_unlock(hashtext('esas.central_grants'))".to_owned(),
    )
    .await?;
    closed?;

    // A provisioner that doesn't own the database only gets a warning from PostgreSQL.
    if open_to_all(&server, &database).await? {
        return Err(TenancyError::CentralOpen(database).into());
    }

    Ok(())
}

async fn open_to_all(server: &AnyConnection, database: &str) -> laravel::Result<bool> {
    let grants: Option<i64> = server
        .query(
            "SELECT count(*) FROM pg_database, aclexplode(coalesce(datacl, acldefault('d', datdba))) AS acl
             WHERE datname = $1 AND acl.grantee = 0 AND acl.privilege_type = 'CONNECT'",
        )
        .bind(database.to_owned())
        .scalar()
        .await?;

    Ok(grants.unwrap_or_default() > 0)
}

/// Signs every runtime role of the tenant out, so that what holds an old password has to sign in
/// again with the current one.
pub async fn disconnect_runtime_roles(tenant: &Tenant) -> laravel::Result<()> {
    let server = tenancy::admin(None)?;
    for role in TenantDatabaseRole::query()
        .filter(TenantDatabaseRole::tenant_id.eq(tenant.id))
        .get()
        .await?
    {
        server
            .query("SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE usename = $1")
            .bind(role.username)
            .statement()
            .await?;
    }

    Ok(())
}

/// Moves companies recorded centrally, before tenants had databases of their own.
async fn import_central_companies(tenant: &Tenant, inside: &AnyConnection) -> laravel::Result<()> {
    let tenant_id = tenant.id;
    let companies: Option<String> =
        db::query!("SELECT json_agg(companies)::text FROM companies WHERE tenant_id = {tenant_id} HAVING count(*) > 0")
            .scalar()
            .await?;
    let branches: Option<String> = db::query!(
        "SELECT json_agg(branches)::text FROM branches
         JOIN companies ON companies.id = branches.company_id
         WHERE companies.tenant_id = {tenant_id} HAVING count(*) > 0"
    )
    .scalar()
    .await?;

    for (table, rows) in [("companies", companies), ("branches", branches)] {
        let Some(rows) = rows else {
            continue;
        };
        let imported = inside
            .query(AssertSqlSafe(format!(
                "INSERT INTO core.{table} SELECT * FROM json_populate_recordset(NULL::core.{table}, $1::json)
                 ON CONFLICT DO NOTHING"
            )))
            .bind(rows)
            .statement()
            .await?
            .rows_affected();

        // Only after copying: moving the sequence under live inserts could repeat an id.
        if imported > 0 {
            execute(
                inside,
                format!(
                    "SELECT setval(pg_get_serial_sequence('core.{table}', 'id'), (SELECT max(id) FROM core.{table}))"
                ),
            )
            .await?;
        }
    }

    Ok(())
}

async fn provision_applications(tenant: &Tenant) -> laravel::Result<()> {
    let mut requested = TenantApplication::query()
        .filter(TenantApplication::tenant_id.eq(tenant.id) & TenantApplication::disabled_at.is_null())
        .get()
        .await?;
    let mut ready: Vec<String> = Vec::new();
    let apps = Catalog::load().await?;

    // The catalog lists prerequisites before what needs them.
    for app in apps.all() {
        let Some(row) = requested.iter_mut().find(|row| row.app_code == app.code) else {
            continue;
        };

        // An application in use stays in use; its newer migrations and grants are applied.
        if row.status == ApplicationStatus::Active {
            ready.push(app.code.clone());
            let error = match build_application(tenant, app).await {
                Ok(()) => None,
                Err(error) => {
                    laravel::report(error);
                    Some("Migrasi gagal. Rinciannya ada di log server.".to_owned())
                }
            };
            if row.error != error {
                update!(row { error: error }).await?;
            }
            continue;
        }

        let missing = app.requires.iter().find(|code| !ready.contains(code));
        let outcome = match missing {
            Some(code) => Err(format!("Menunggu {code} berhasil disiapkan.")),
            None => build_application(tenant, app).await.map_err(|error| {
                laravel::report(error);
                "Gagal disiapkan. Rinciannya ada di log server.".to_owned()
            }),
        };

        match outcome {
            Ok(()) => {
                update!(row {
                    status: ApplicationStatus::Active,
                    error: None,
                })
                .await?;
                ready.push(app.code.clone());
            }
            Err(message) => {
                update!(row {
                    status: ApplicationStatus::Failed,
                    error: Some(message),
                })
                .await?;
            }
        }
    }

    Ok(())
}

async fn build_application(tenant: &Tenant, app: &BusinessApp) -> laravel::Result<()> {
    let capability = app.code.to_lowercase();
    let database = tenancy::database_of(tenant)?;
    let owner = tenancy::role_name(tenant, OWNER)?;
    let inside = tenancy::admin(Some(&database))?;

    execute(
        &inside,
        format!(r#"CREATE SCHEMA IF NOT EXISTS "{capability}" AUTHORIZATION "{owner}""#),
    )
    .await?;
    migrate(tenant, &capability).await?;
    grant_role(tenant, &inside, &capability, "SELECT, INSERT, UPDATE, DELETE").await?;
    if CORE_READERS.contains(&capability.as_str()) {
        grant_core_reading(tenant, &inside, &capability).await?;
    }
    tenancy::unpooled(tenant, &capability)
        .await?
        .query("SELECT 1")
        .unprepared()
        .await?;

    Ok(())
}

/// Applications that may read, and never write, the companies and branches every application of
/// a tenant shares, and the tables that is.
pub(crate) const CORE_READERS: [&str; 1] = ["hrms"];
pub(crate) const SHARED_TABLES: [&str; 2] = ["companies", "branches"];

async fn grant_core_reading(tenant: &Tenant, inside: &AnyConnection, capability: &str) -> laravel::Result<()> {
    let username = tenancy::role_name(tenant, capability)?;
    for statement in [
        format!(r#"GRANT USAGE ON SCHEMA {CORE} TO "{username}""#),
        format!(
            r#"GRANT SELECT ON {} TO "{username}""#,
            SHARED_TABLES.map(|table| format!("{CORE}.{table}")).join(", ")
        ),
    ] {
        execute(inside, statement).await?;
    }

    Ok(())
}

/// An application the platform has no migrations for has a schema with no tables.
async fn migrate(tenant: &Tenant, capability: &str) -> laravel::Result<()> {
    let migrations = laravel::resolve::<TenantMigrations>().await?;
    if let Some(set) = migrations.of(capability) {
        migrator::run(tenant, capability, set).await?;
    }

    Ok(())
}

/// Lets a role sign in only while its tenant, and its application, are in use.
async fn apply_logins(tenant: &Tenant) -> laravel::Result<()> {
    let roles = TenantDatabaseRole::query()
        .filter(TenantDatabaseRole::tenant_id.eq(tenant.id))
        .get()
        .await?;

    if roles.is_empty() {
        return Ok(());
    }

    let enabled: Vec<String> = TenantApplication::query()
        .filter(TenantApplication::tenant_id.eq(tenant.id) & TenantApplication::disabled_at.is_null())
        .pluck(TenantApplication::app_code)
        .await?;
    let server = tenancy::admin(None)?;

    for role in roles {
        let username = tenancy::identifier(role.username)?;
        let allowed = tenant.status != TenantStatus::Suspended
            && (role.capability == CORE || enabled.iter().any(|code| code.eq_ignore_ascii_case(&role.capability)));
        let login = if allowed { "LOGIN" } else { "NOLOGIN" };
        execute(&server, format!(r#"ALTER ROLE "{username}" {login}"#)).await?;

        if !allowed {
            server
                .query("SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE usename = $1")
                .bind(username)
                .statement()
                .await?;
        }
    }

    if tenant.status == TenantStatus::Suspended {
        support::close(tenant).await?;
    }

    Ok(())
}

async fn exists(connection: &AnyConnection, query: &'static str, name: &str) -> laravel::Result<bool> {
    let count: Option<i64> = connection.query(query).bind(name.to_owned()).scalar().await?;

    Ok(count.is_some_and(|count| count > 0))
}

/// Runs a statement built from validated names. See the module documentation of `tenancy`.
async fn execute(connection: &AnyConnection, statement: String) -> laravel::Result<()> {
    connection.query(AssertSqlSafe(statement)).unprepared().await?;

    Ok(())
}
