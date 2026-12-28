use app::actions::{oauth, tenants};
use app::models::{Role, Tenant, TenantStatus, User};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::json;

const SECRET: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";

async fn superadmin() -> laravel::Result<User> {
    let user = User::factory().with_two_factor(SECRET).superadmin().create().await?;

    User::find_or_fail(user.id).await
}

async fn person(name: &str, email: &str) -> laravel::Result<User> {
    let mut user = User::factory().create().await?;
    laravel::model::update!(user {
        name: name,
        email: email
    })
    .await?;

    User::find_or_fail(user.id).await
}

/// A session whose owner has just entered an authenticator code.
fn fresh() -> serde_json::Value {
    json!({ "auth_time": laravel::now().timestamp().as_second() })
}

async fn change(app: &Application, admin: &User, method: &str, path: &str) -> TestResponse {
    let request = match method {
        "POST" => app.post(path),
        "PUT" => app.put(path),
        _ => app.delete(path),
    };

    request
        .acting_as(admin)
        .with_session(fresh())
        .form([("reason", "permintaan pemilik")])
        .await
}

#[laravel::test]
async fn people_are_searched_and_filtered(app: Application) -> laravel::Result<()> {
    let admin = superadmin().await?;
    person("Sari Dewi", "sari@contoh.test").await?;
    let budi = person("Budi Santoso", "budi@contoh.test").await?;
    app::actions::accounts::suspend(budi).await?;

    app.get("/superadmin/users?q=sari")
        .acting_as(&admin)
        .await
        .assert_inertia()
        .component("superadmin/Users")
        .equals("users.total", 1)
        .equals("users.data.0.email", "sari@contoh.test");
    app.get("/superadmin/users?status=suspended")
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals("users.total", 1)
        .equals("users.data.0.email", "budi@contoh.test")
        .equals("counts.all", 3)
        .equals("counts.suspended", 1);

    Ok(())
}

#[laravel::test]
async fn a_person_is_shown_with_what_they_belong_to_and_are_signed_in_to(app: Application) -> laravel::Result<()> {
    let admin = superadmin().await?;
    let sari = person("Sari Dewi", "sari@contoh.test").await?;
    tenants::create(&sari, "PT Maju Jaya", "maju-jaya").await?;
    let (client, _) =
        oauth::register_client("Portal", &["http://localhost:4001/callback".to_owned()], None, true).await?;
    oauth::issue_tokens(client.id, sari.id).await?;

    app.get(format!("/superadmin/users/{}", sari.id))
        .acting_as(&admin)
        .await
        .assert_inertia()
        .component("superadmin/User")
        .equals("person.email", "sari@contoh.test")
        .equals("organizations.0.slug", "maju-jaya")
        .equals("applications.0.name", "Portal");

    Ok(())
}

#[laravel::test]
async fn the_operator_looks_after_an_account(app: Application) -> laravel::Result<()> {
    let admin = superadmin().await?;
    let user = User::factory().with_two_factor(SECRET).create().await?;
    let user = User::find_or_fail(user.id).await?;
    let path = format!("/superadmin/users/{}", user.id);
    let reload = || User::find_or_fail(user.id);

    change(&app, &admin, "POST", &format!("{path}/suspension"))
        .await
        .assert_redirect();
    assert!(reload().await?.is_suspended());
    change(&app, &admin, "DELETE", &format!("{path}/suspension"))
        .await
        .assert_redirect();
    assert!(!reload().await?.is_suspended());
    change(&app, &admin, "DELETE", &format!("{path}/two-factor"))
        .await
        .assert_redirect();
    assert!(!reload().await?.has_two_factor());
    let before = reload().await?;
    change(&app, &admin, "POST", &format!("{path}/securing"))
        .await
        .assert_redirect();
    assert_ne!(reload().await?.password, before.password);

    change(&app, &admin, "DELETE", &path)
        .await
        .assert_redirect_to("/superadmin/users");
    assert!(User::find(user.id).await?.is_none());

    for action in [
        "admin_user_suspended",
        "admin_user_restored",
        "admin_user_mfa_reset",
        "admin_user_secured",
        "admin_user_deleted",
    ] {
        app.assert_database_has("audit_events", json!({ "user_id": admin.id, "action": action }))
            .await;
    }

    Ok(())
}

#[laravel::test]
async fn superadmin_accounts_are_only_changed_from_the_terminal(app: Application) -> laravel::Result<()> {
    let admin = superadmin().await?;
    let other = superadmin().await?;

    for target in [&admin, &other] {
        let path = format!("/superadmin/users/{}", target.id);
        for (method, path) in [
            ("POST", format!("{path}/suspension")),
            ("POST", format!("{path}/securing")),
            ("DELETE", format!("{path}/two-factor")),
            ("DELETE", path.clone()),
        ] {
            change(&app, &admin, method, &path).await.assert_invalid(&["user"]);
        }
        let target = User::find_or_fail(target.id).await?;
        assert!(!target.is_suspended() && target.has_two_factor());
    }

    Ok(())
}

#[laravel::test]
async fn the_only_owner_of_a_shared_tenant_is_not_deleted(app: Application) -> laravel::Result<()> {
    let admin = superadmin().await?;
    let owner = person("Sari Dewi", "sari@contoh.test").await?;
    let tenant = tenants::create(&owner, "PT Maju Jaya", "maju-jaya").await?;
    let member = person("Budi Santoso", "budi@contoh.test").await?;
    let invitation = tenants::invite(&tenant, &member.email, Role::Member).await?;
    tenants::accept(invitation, &member).await?;

    change(&app, &admin, "DELETE", &format!("/superadmin/users/{}", owner.id))
        .await
        .assert_invalid(&["user"]);
    assert!(User::find(owner.id).await?.is_some());

    Ok(())
}

#[laravel::test]
async fn the_operator_looks_after_a_tenant(app: Application) -> laravel::Result<()> {
    let admin = superadmin().await?;
    let owner = person("Sari Dewi", "sari@contoh.test").await?;
    let tenant = tenants::create(&owner, "PT Maju Jaya", "maju-jaya").await?;
    tenants::activate(&tenant, "hrms").await?;
    let reload = || Tenant::find_or_fail(tenant.id);

    app.get("/superadmin/tenants?q=maju")
        .acting_as(&admin)
        .await
        .assert_inertia()
        .component("superadmin/Tenants")
        .equals("tenants.total", 1)
        .equals("tenants.data.0.members", 1)
        .equals("tenants.data.0.applications", 1);
    app.get("/superadmin/tenants/maju-jaya")
        .acting_as(&admin)
        .await
        .assert_inertia()
        .component("superadmin/Tenant")
        .equals("tenant.status", "active")
        .equals("members.0.email", "sari@contoh.test")
        .equals("applications.0.code", "HRMS");

    change(&app, &admin, "POST", "/superadmin/tenants/maju-jaya/suspension")
        .await
        .assert_redirect();
    assert_eq!(reload().await?.status, TenantStatus::Suspended);
    assert!(tenants::granting(owner.id, "HRMS").await?.is_empty());

    change(&app, &admin, "DELETE", "/superadmin/tenants/maju-jaya/suspension")
        .await
        .assert_redirect();
    assert_eq!(reload().await?.status, TenantStatus::Active);

    change(&app, &admin, "POST", "/superadmin/tenants/maju-jaya/provisioning")
        .await
        .assert_redirect();
    app.assert_database_has(
        "audit_events",
        json!({ "user_id": admin.id, "tenant_id": tenant.id, "action": "admin_tenant_suspended" }),
    )
    .await;

    // The tenant sees that the platform did it, not who.
    app.get("/t/maju-jaya/audit")
        .acting_as(&owner)
        .await
        .assert_see("Pengelola platform");

    Ok(())
}
