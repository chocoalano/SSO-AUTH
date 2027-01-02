use std::collections::BTreeMap;
use std::path::PathBuf;

use laravel::console::{Console, command};
use laravel::prelude::*;

use crate::actions::tenants;
use crate::models::{AuditEvent, Tenant, TenantApplication, TenantDatabaseRole, TenantStatus};
use crate::tenancy::migrator::{self, TenantMigrations};
use crate::tenancy::{self, audit, backup, provisioner, support};

/// Prepare tenant databases, resuming whatever was left unfinished.
#[command("tenants:provision")]
async fn provision(
    /// One tenant's slug, or every tenant.
    slug: Option<String>,
    console: &mut Console,
) -> laravel::Result<()> {
    let mut failed = false;

    for tenant in matching(slug).await? {
        provisioner::reconcile(tenant.id).await?;
        let tenant = Tenant::find_or_fail(tenant.id).await?;

        match &tenant.provisioning_error {
            Some(error) => {
                failed = true;
                console.error(format!("{}: {error}", tenant.slug));
            }
            None => console.line(format!("{}: {:?}", tenant.slug, tenant.status)),
        }
    }

    if failed {
        return Err(laravel::abort(500));
    }

    Ok(())
}

/// Turn on an application for a tenant, with what it requires. Active owners may then open it.
#[command("tenants:activate")]
async fn activate(
    slug: String,
    /// A code from the catalog, such as `hrms`.
    application: String,
    console: &mut Console,
) -> laravel::Result<()> {
    let tenant = named(&slug).await?;
    let activated = tenants::activate(&tenant, &application).await?;

    if activated.is_empty() {
        console.info(format!("{application} sudah aktif untuk {slug}."));
    } else {
        let activated = activated.join(", ");
        AuditEvent::record_system(&tenant, "application_activated", activated.clone()).await?;
        console.success(format!(
            "{activated} diaktifkan untuk {slug}. Databasenya disiapkan oleh worker antrean `provisioning`."
        ));
    }

    Ok(())
}

/// Apply pending migrations to tenant databases. One tenant failing doesn't stop the others.
#[command("tenants:migrate")]
async fn migrate(
    /// One tenant's slug, or every tenant.
    slug: Option<String>,
    console: &mut Console,
) -> laravel::Result<u8> {
    let mut failed = 0;

    for tenant in matching(slug).await? {
        provisioner::reconcile(tenant.id).await?;
        let tenant = Tenant::find_or_fail(tenant.id).await?;
        let broken: Vec<String> = TenantApplication::query()
            .filter(TenantApplication::tenant_id.eq(tenant.id) & TenantApplication::error.is_not_null())
            .pluck(TenantApplication::app_code)
            .await?;

        if tenant.provisioning_error.is_none() && broken.is_empty() {
            console.line(format!("{}: terbaru", tenant.slug));
        } else {
            failed += 1;
            console.error(format!(
                "{}: gagal {}",
                tenant.slug,
                tenant.provisioning_error.unwrap_or_else(|| broken.join(", "))
            ));
        }
    }

    Ok(u8::from(failed > 0))
}

/// Which migrations each tenant database has run and which wait. With a slug, every one of them.
/// Fails when anything waits or can't be read.
#[command("tenants:migration-status")]
async fn migration_status(
    /// One tenant's slug, or every tenant.
    slug: Option<String>,
    console: &mut Console,
) -> laravel::Result<u8> {
    let bundled = laravel::resolve::<TenantMigrations>().await?;
    let detailed = slug.is_some();
    let mut behind = false;

    for tenant in matching(slug).await? {
        let schemas: Vec<String> = TenantDatabaseRole::query()
            .filter(TenantDatabaseRole::tenant_id.eq(tenant.id))
            .order_by(TenantDatabaseRole::capability.asc())
            .pluck(TenantDatabaseRole::capability)
            .await?;
        if tenant.database_name.is_none() || schemas.is_empty() {
            console.line(format!("{}: database belum disiapkan", tenant.slug));
            continue;
        }

        for schema in schemas {
            let Some(migrations) = bundled.of(&schema) else {
                continue;
            };
            let name = format!("{} {schema}", tenant.slug);
            let status = match migrator::status(&tenant, &schema, migrations).await {
                Ok(status) => status,
                Err(error) => {
                    laravel::report(error);
                    behind = true;
                    console.line(format!("{name}: tidak terbaca, rinciannya ada di log server"));
                    continue;
                }
            };

            behind |= !status.pending.is_empty();
            console.line(format!(
                "{name}: {} diterapkan, {} tertunda",
                status.ran.len(),
                status.pending.len()
            ));
            if detailed {
                for done in &status.ran {
                    console.line(format!("  batch {}  {}", done.batch, done.name));
                }
            }
            for waiting in &status.pending {
                console.line(format!("  tertunda  {waiting}"));
            }
        }
    }

    Ok(u8::from(behind))
}

/// Whether the server has connections enough for every pool that may be open at once. Fails when it
/// hasn't. Connections to the account database are not part of the sum.
#[command("tenants:connections")]
async fn connections(
    /// Processes of each program that keeps pools of its own: web, worker, scheduler.
    #[arg(long, default_value_t = 3)]
    processes: u32,
    /// The applications' TENANCY_POOL_MAX.
    #[arg(long, default_value_t = 3)]
    pool: u32,
    /// The applications' TENANCY_POOL_LIMIT.
    #[arg(long, default_value_t = 50)]
    pool_limit: u32,
    console: &mut Console,
) -> laravel::Result<u8> {
    let server = audit::connections().await?;
    let active = Tenant::query()
        .filter(Tenant::status.eq(TenantStatus::Active))
        .order_by(Tenant::id.asc())
        .get()
        .await?;
    let ids: Vec<u64> = active.iter().map(|tenant| tenant.id).collect();
    let enabled: Vec<String> = TenantApplication::query()
        .filter(TenantApplication::tenant_id.is_in(ids) & TenantApplication::disabled_at.is_null())
        .pluck(TenantApplication::app_code)
        .await?;
    let mut applications = BTreeMap::<String, u64>::new();
    for code in enabled {
        *applications.entry(code.to_lowercase()).or_default() += 1;
    }

    let available = server.max - server.reserved;
    console.line(format!(
        "Server: max_connections {}, dicadangkan {}, tersedia {available}, terpakai sekarang {}.",
        server.max, server.reserved, server.used
    ));
    let tenants = active.len() as u64;
    let mut per_process = tenants * u64::from(tenancy::POOL);
    console.line(format!(
        "platform core: {tenants} tenant × {} = {per_process}",
        tenancy::POOL
    ));
    for (code, tenants) in applications {
        let kept = tenants.min(u64::from(pool_limit));
        let needed = kept * u64::from(pool);
        per_process += needed;
        console.line(format!("{code}: {kept} tenant × {pool} = {needed}"));
    }
    let worst = per_process * u64::from(processes);
    console.line(format!(
        "terburuk: {per_process} × {processes} proses = {worst} dari {available} tersedia (di luar database pusat)."
    ));

    for tenant in &active {
        let Some(database) = &tenant.database_name else {
            continue;
        };
        let open = server.by_database.get(database).copied().unwrap_or(0);
        console.line(format!("{}: {open} koneksi sekarang", tenant.slug));
    }

    let short = i128::from(worst) > i128::from(available);
    if short {
        console.line("Anggaran melebihi koneksi yang tersedia: kecilkan pool atau besarkan max_connections.");
    }

    Ok(u8::from(short))
}

/// Take a tenant database that has no identity marker as the tenant's own, after checking it.
#[command("tenants:adopt")]
async fn adopt(slug: String, console: &mut Console) -> laravel::Result<()> {
    let tenant = named(&slug).await?;
    provisioner::adopt(&tenant).await?;
    AuditEvent::record_operator(&tenant, "tenant_database_adopted").await?;
    console.success(format!("Database {slug} sudah ditandai."));

    Ok(())
}

/// Prepare support access to tenant databases: the roles, who may use them, and the log in the
/// tenant's own database. A tenant that predates it is migrated first. Repeating it changes nothing.
#[command("tenants:support-provision")]
async fn support_provision(
    /// One tenant's slug, or every tenant.
    slug: Option<String>,
    console: &mut Console,
) -> laravel::Result<u8> {
    let mut failed = false;

    for tenant in matching(slug).await? {
        if tenant.database_name.is_none() {
            console.line(format!("{}: database belum disiapkan", tenant.slug));
            continue;
        }
        if tenant.status == TenantStatus::Suspended {
            console.line(format!("{}: ditangguhkan, akses dukungan tetap tertutup", tenant.slug));
            continue;
        }

        provisioner::reconcile(tenant.id).await?;
        let tenant = Tenant::find_or_fail(tenant.id).await?;
        if tenant.provisioning_error.is_none() && support::is_ready(&tenant).await? {
            console.line(format!("{}: akses dukungan siap", tenant.slug));
        } else {
            failed = true;
            console.error(format!(
                "{}: {}",
                tenant.slug,
                tenant
                    .provisioning_error
                    .unwrap_or_else(|| "akses dukungan belum siap".to_owned())
            ));
        }
    }

    Ok(u8::from(failed))
}

/// Check on the server that no runtime role reaches beyond its own tenant and application.
#[command("tenants:audit-privileges")]
async fn audit_privileges(console: &mut Console) -> laravel::Result<u8> {
    let report = audit::privileges().await?;
    for warning in &report.warnings {
        console.info(format!("Perhatian: {warning}"));
    }
    for exception in &report.exceptions {
        console.info(format!("Pengecualian: {exception}"));
    }
    for violation in &report.violations {
        console.error(violation.clone());
    }
    if report.violations.is_empty() {
        console.success("Tidak ada hak yang melintasi tenant atau aplikasi.");
    }

    Ok(u8::from(!report.violations.is_empty()))
}

/// After TENANCY_SHARED_PASSWORD changed: give every runtime role the new password and sign them
/// out. Applications must restart with the same value.
#[command("tenants:rotate-shared-password")]
async fn rotate_shared_password(console: &mut Console) -> laravel::Result<u8> {
    let mut failed = false;

    for tenant in matching(None).await? {
        if tenant.database_name.is_none() {
            continue;
        }
        provisioner::reconcile(tenant.id).await?;
        let tenant = Tenant::find_or_fail(tenant.id).await?;
        if let Some(error) = &tenant.provisioning_error {
            failed = true;
            console.error(format!("{}: {error}", tenant.slug));
            continue;
        }
        provisioner::disconnect_runtime_roles(&tenant).await?;
        AuditEvent::record_operator(&tenant, "tenant_password_rotated").await?;
        console.line(format!("{}: diganti", tenant.slug));
    }

    Ok(u8::from(failed))
}

/// Close a tenant to its members and applications, keeping its data.
#[command("tenants:suspend")]
async fn suspend(slug: String) -> laravel::Result<()> {
    let mut tenant = named(&slug).await?;
    tenants::close(&mut tenant).await?;
    provisioner::reconcile(tenant.id).await?;

    AuditEvent::record_operator(&tenant, "tenant_suspended").await
}

/// Reopen a suspended tenant.
#[command("tenants:resume")]
async fn resume(slug: String) -> laravel::Result<()> {
    let mut tenant = named(&slug).await?;

    tenants::reopen(&mut tenant).await?;
    provisioner::reconcile(tenant.id).await?;

    AuditEvent::record_operator(&tenant, "tenant_resumed").await
}

/// Write an encrypted backup of tenant databases, and of the account database when no slug is given.
#[command("tenants:backup")]
async fn create_backup(
    /// One tenant's slug, or every tenant.
    slug: Option<String>,
    console: &mut Console,
) -> laravel::Result<u8> {
    let mut failed = false;
    if slug.is_none() {
        console.line(backup::create_central().await?.display().to_string());
    }
    for tenant in matching(slug).await? {
        if tenant.database_name.is_none() {
            continue;
        }
        // One tenant that can't be dumped must not leave the rest without a backup.
        match backup::create(&tenant).await {
            Ok(file) => console.line(file.display().to_string()),
            Err(error) => {
                failed = true;
                console.error(format!("{}: {error}", tenant.slug));
            }
        }
    }

    Ok(u8::from(failed))
}

/// Restore a backup into a new, separate database.
#[command("tenants:restore")]
async fn restore(
    /// The file written by `tenants:backup`.
    file: String,
    console: &mut Console,
) -> laravel::Result<()> {
    let database = backup::restore(&PathBuf::from(file)).await?;
    console.info(format!(
        "Dipulihkan ke database {database}. Database yang aktif tidak diubah."
    ));

    Ok(())
}

async fn named(slug: &str) -> laravel::Result<Tenant> {
    Tenant::first_where(Tenant::slug.eq(slug)).await?.or_abort(404)
}

async fn matching(slug: Option<String>) -> laravel::Result<Vec<Tenant>> {
    match slug {
        Some(slug) => Ok(vec![named(&slug).await?]),
        None => Tenant::query().order_by(Tenant::id.asc()).get().await,
    }
}
