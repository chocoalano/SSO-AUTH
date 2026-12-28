use app::actions::{oauth, tenants};
use app::models::{Role, Tenant, TenantApplication, User};
use laravel::testing::prelude::*;

const SWITCH: &str = "/t/maju-jaya/apps/hrms/access-management";

async fn tenant_with_hrms() -> laravel::Result<(User, Tenant)> {
    let owner = User::factory().create().await?;
    let tenant = tenants::create(&owner, "PT Maju Jaya", "maju-jaya").await?;
    tenants::activate(&tenant, "hrms").await?;

    Ok((owner, tenant))
}

async fn member(tenant: &Tenant, role: Role) -> laravel::Result<User> {
    let user = User::factory().create().await?;
    tenants::accept(tenants::invite(tenant, &user.email, role).await?, &user).await?;

    Ok(user)
}

async fn manages_access(tenant: &Tenant) -> laravel::Result<bool> {
    let query = TenantApplication::tenant_id.eq(tenant.id) & TenantApplication::app_code.eq("HRMS");

    Ok(TenantApplication::first_where(query)
        .await?
        .expect("HRMS was activated")
        .manages_access)
}

#[laravel::test]
async fn managing_access_is_off_until_an_admin_turns_it_on(app: Application) -> laravel::Result<()> {
    let (_, tenant) = tenant_with_hrms().await?;
    let admin = member(&tenant, Role::Admin).await?;
    assert!(!manages_access(&tenant).await?);

    app.put(SWITCH)
        .acting_as(&admin)
        .form([("enabled", "true")])
        .await
        .assert_redirect();

    assert!(manages_access(&tenant).await?);
    app.assert_database_has("audit_events", json!({ "action": "app_access_management_enabled" }))
        .await;

    app.put(SWITCH)
        .acting_as(&admin)
        .form([("enabled", "false")])
        .await
        .assert_redirect();

    assert!(!manages_access(&tenant).await?);

    Ok(())
}

#[laravel::test]
async fn a_member_cannot_turn_it_on(app: Application) -> laravel::Result<()> {
    let (_, tenant) = tenant_with_hrms().await?;
    let plain = member(&tenant, Role::Member).await?;

    app.put(SWITCH)
        .acting_as(&plain)
        .form([("enabled", "true")])
        .await
        .assert_forbidden();

    assert!(!manages_access(&tenant).await?);

    Ok(())
}

#[laravel::test]
async fn it_cannot_be_turned_on_for_an_application_the_tenant_lacks(app: Application) -> laravel::Result<()> {
    let (owner, _) = tenant_with_hrms().await?;

    app.put("/t/maju-jaya/apps/gams/access-management")
        .acting_as(&owner)
        .form([("enabled", "true")])
        .from("/t/maju-jaya/apps")
        .await
        .assert_redirect_back_with_errors(&["application"]);

    Ok(())
}

#[laravel::test]
async fn deactivating_the_application_turns_it_off(app: Application) -> laravel::Result<()> {
    let (owner, tenant) = tenant_with_hrms().await?;
    app.put(SWITCH)
        .acting_as(&owner)
        .form([("enabled", "true")])
        .await
        .assert_redirect();

    tenants::deactivate(&tenant, "hrms").await?;
    tenants::activate(&tenant, "hrms").await?;

    assert!(!manages_access(&tenant).await?);

    Ok(())
}

#[laravel::test]
async fn the_switch_is_offered_only_where_the_application_can_ask(app: Application) -> laravel::Result<()> {
    let (owner, _) = tenant_with_hrms().await?;

    app.get("/t/maju-jaya/apps")
        .acting_as(&owner)
        .await
        .assert_inertia()
        .equals("applications.0.code", "HRMS")
        .equals("applications.0.managesAccess", json!(null));

    let (client, _) =
        oauth::register_client("HRMS", &["http://localhost:4001/callback".to_owned()], None, true).await?;
    oauth::link_to_application(client, "hrms", None).await?;

    app.get("/t/maju-jaya/apps")
        .acting_as(&owner)
        .await
        .assert_inertia()
        .equals("applications.0.managesAccess", false);

    Ok(())
}
