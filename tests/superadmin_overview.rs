use app::actions::{oidc, tenants};
use app::models::{SigningKey, User};
use laravel::testing::prelude::*;
use serde_json::json;

const SECRET: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";

async fn superadmin() -> laravel::Result<User> {
    let user = User::factory().with_two_factor(SECRET).superadmin().create().await?;

    User::find_or_fail(user.id).await
}

fn fresh() -> serde_json::Value {
    json!({ "auth_time": laravel::now().timestamp().as_second() })
}

#[laravel::test]
async fn the_overview_counts_the_platform_and_says_what_needs_attention(app: Application) -> laravel::Result<()> {
    let admin = superadmin().await?;
    let owner = User::factory().create().await?;
    let tenant = tenants::create(&owner, "PT Maju Jaya", "maju-jaya").await?;
    tenants::activate(&tenant, "hrms").await?;

    app.get("/superadmin")
        .acting_as(&admin)
        .await
        .assert_inertia()
        .component("superadmin/Overview")
        .equals("stats.users", 2)
        .equals("stats.tenants", 1)
        .equals("stats.activeTenants", 1)
        .equals("adoption.0.code", "HRMS")
        .equals("adoption.0.tenants", 1)
        // No scheduler has run here.
        .equals("attention.0.key", "scheduler");

    app.command("platform:heartbeat").await.assert_successful();
    app.get("/superadmin")
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals("attention.0.key", "admins");

    Ok(())
}

#[laravel::test]
async fn the_clock_the_pages_count_proof_against_is_in_seconds(app: Application) -> laravel::Result<()> {
    let admin = superadmin().await?;
    let before = laravel::now().timestamp().as_second();

    // The pages subtract seconds from it; an ISO string would blank the whole page.
    app.get("/superadmin")
        .acting_as(&admin)
        .await
        .assert_inertia()
        .satisfies("admin.now", |now: i64| now >= before);

    Ok(())
}

#[laravel::test]
async fn billing_security_and_audit_have_their_pages(app: Application) -> laravel::Result<()> {
    let admin = superadmin().await?;
    app::actions::accounts::suspend(User::factory().create().await?).await?;

    for (path, component) in [
        ("/superadmin/billing", "superadmin/Billing"),
        ("/superadmin/security", "superadmin/Security"),
        ("/superadmin/audit", "superadmin/Audit"),
    ] {
        app.get(path)
            .acting_as(&admin)
            .await
            .assert_inertia()
            .component(component);
    }
    app.get("/superadmin/security")
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals("admins.0.email", admin.email.as_str());
    app.get("/superadmin/audit?kind=security")
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals("events.total", 1)
        .equals("events.data.0.action", "suspended");

    Ok(())
}

#[laravel::test]
async fn the_signing_key_is_rotated_from_the_panel(app: Application) -> laravel::Result<()> {
    let admin = superadmin().await?;
    let old = oidc::rotate_key(false).await?;

    app.post("/superadmin/security/signing-keys")
        .acting_as(&admin)
        .with_session(fresh())
        .json(json!({ "revoke_old": true, "reason": "kunci diduga bocor" }))
        .await
        .assert_redirect();

    let keys = SigningKey::query().get().await?;
    assert_eq!(keys.len(), 1);
    assert_ne!(keys[0].kid, old.kid);
    app.assert_database_has("audit_events", json!({ "action": "admin_signing_key_rotated" }))
        .await;

    Ok(())
}

#[laravel::test]
async fn one_search_finds_people_tenants_and_applications(app: Application) -> laravel::Result<()> {
    let admin = superadmin().await?;
    let owner = User::factory().create().await?;
    tenants::create(&owner, "PT Cahaya Timur", "cahaya-timur").await?;
    app::actions::oauth::register_client(
        "Cahaya Portal",
        &["http://localhost:4001/callback".to_owned()],
        None,
        true,
    )
    .await?;

    app.get("/superadmin/search?q=cahaya")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_json_path("tenants.0.slug", "cahaya-timur")
        .assert_json_path("clients.0.name", "Cahaya Portal")
        .assert_json_path("users", json!([]));
    app.get("/superadmin/search?q=a")
        .acting_as(&admin)
        .await
        .assert_json_path("tenants", json!([]));

    Ok(())
}
