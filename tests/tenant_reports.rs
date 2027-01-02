//! What an operator reads about tenant databases: which migrations ran, and whether the server has
//! connections enough for them.

use app::actions::tenants;
use app::models::{Tenant, User};
use app::tenancy::migrator::TenantMigrations;
use laravel::db;
use laravel::queue;
use laravel::testing::prelude::*;

async fn tenant_with(slug: &str, apps: &[&str]) -> laravel::Result<Tenant> {
    let user = User::factory().create().await?;
    let tenant = tenants::create(&user, slug, slug).await?;
    for app in apps {
        tenants::activate(&tenant, app).await?;
    }

    Tenant::find_or_fail(tenant.id).await
}

#[laravel::test]
async fn migration_status_shows_what_ran_and_what_is_waiting(app: Application) -> laravel::Result<()> {
    tenant_with("maju-jaya", &["hrms"]).await?;

    app.command("tenants:migration-status maju-jaya")
        .await
        .assert_successful()
        .assert_output_contains("maju-jaya core: 3 diterapkan, 0 tertunda")
        .assert_output_contains("maju-jaya hrms: 1 diterapkan, 0 tertunda")
        .assert_output_contains("batch 1  2026_12_31_000000_create_support_events")
        .assert_output_contains("batch 1  2026_12_31_100000_allow_change_events")
        .assert_output_contains("batch 1  2026_01_01_000000_create_people_table");

    let mut later = db::migrations!("tests/fixtures/apps/HRMS/database/tenant");
    later.add(db::migrations!("tests/fixtures/later"));
    app.swap(TenantMigrations::bundled().with("hrms", later));

    // Twice: the report only reads, so what was waiting still is.
    for _ in 0..2 {
        app.command("tenants:migration-status maju-jaya")
            .await
            .assert_failed()
            .assert_output_contains("maju-jaya hrms: 1 diterapkan, 1 tertunda")
            .assert_output_contains("tertunda  2026_01_02_000000_create_posts_table");
    }

    Ok(())
}

#[laravel::test]
async fn migration_status_goes_through_every_tenant(app: Application) -> laravel::Result<()> {
    tenant_with("maju-jaya", &[]).await?;
    let _queue = queue::fake();
    tenant_with("pt-antre", &[]).await?;

    app.command("tenants:migration-status")
        .await
        .assert_successful()
        .assert_output_contains("maju-jaya core: 3 diterapkan, 0 tertunda")
        .assert_output_contains("pt-antre: database belum disiapkan");

    Ok(())
}

#[laravel::test]
async fn the_connection_budget_adds_up_what_the_pools_may_open(app: Application) -> laravel::Result<()> {
    tenant_with("maju-jaya", &["hrms"]).await?;
    tenant_with("pt-lain", &[]).await?;

    app.command("tenants:connections --processes=2 --pool=3")
        .await
        .assert_successful()
        .assert_output_contains("max_connections")
        .assert_output_contains("platform core: 2 tenant × 2 = 4")
        .assert_output_contains("hrms: 1 tenant × 3 = 3")
        .assert_output_contains("terburuk: 7 × 2 proses = 14");

    Ok(())
}

#[laravel::test]
async fn a_budget_the_server_cannot_carry_fails_the_command(app: Application) -> laravel::Result<()> {
    tenant_with("maju-jaya", &["hrms"]).await?;
    tenant_with("pt-lain", &["hrms"]).await?;

    // Only one pool is kept at once, so the second tenant adds nothing for the application.
    app.command("tenants:connections --processes=100000 --pool=3 --pool-limit=1")
        .await
        .assert_failed()
        .assert_output_contains("hrms: 1 tenant × 3 = 3")
        .assert_output_contains("melebihi");

    Ok(())
}
