use app::actions::{access, oauth, tenants};
use app::models::{AuditEvent, OauthClient, Role, Tenant, User};
use laravel::testing::prelude::*;
use serde_json::Value;

async fn client(name: &str) -> laravel::Result<OauthClient> {
    let (client, _) = oauth::register_client(name, &["http://localhost:4001/callback".to_owned()], None, true).await?;

    Ok(client)
}

#[laravel::test]
async fn only_applications_that_still_hold_access_are_listed(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let other = User::factory().create().await?;
    let hrms = client("HRMS").await?;
    // Two sign-ins to one application are one entry.
    oauth::issue_tokens(hrms.id, user.id).await?;
    oauth::issue_tokens(hrms.id, user.id).await?;
    oauth::issue_tokens(client("Payroll").await?.id, other.id).await?;

    app.get("/account")
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("applications", 1)
        .equals("applications.0.name", "HRMS");

    oauth::revoke_all(user.id).await?;

    app.get("/account")
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("applications", 0);

    Ok(())
}

#[laravel::test]
async fn an_application_drops_off_once_its_access_has_run_out(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    oauth::issue_tokens(client("HRMS").await?.id, user.id).await?;

    app.travel(31.days());

    app.get("/account")
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("applications", 0);

    Ok(())
}

#[laravel::test]
async fn the_account_lists_the_organizations_the_person_belongs_to(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let other = User::factory().create().await?;
    tenants::create(&user, "PT Maju Jaya", "maju-jaya").await?;
    tenants::create(&other, "PT Lain", "pt-lain").await?;

    app.get("/account")
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("organizations", 1)
        .equals("organizations.0.name", "PT Maju Jaya")
        .equals("organizations.0.slug", "maju-jaya")
        .equals("organizations.0.role", "owner");

    Ok(())
}

#[laravel::test]
async fn the_account_shows_its_own_security_history(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let other = User::factory().create().await?;
    AuditEvent::record(user.id, "login", Some("10.0.0.1".to_owned())).await?;
    AuditEvent::record(other.id, "login", Some("10.0.0.2".to_owned())).await?;
    // Work done inside a tenant belongs to that tenant's own log.
    let tenant = tenants::create(&user, "PT Maju Jaya", "maju-jaya").await?;
    AuditEvent::record_change(&user, &tenant, "company_created", "PT Anak").await?;
    AuditEvent::record_failed_login(Some(user.id), &user.email, "10.0.0.9".to_owned()).await?;

    app.get("/account")
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("activity", 2)
        .equals("activity.0.action", "login_failed")
        .equals("activity.0.ip", "10.0.0.9")
        .equals("activity.1.action", "login")
        .equals("failedAttempts", 1)
        .equals("passwordChangedAt", Value::Null);

    app.travel(31.days());
    AuditEvent::record(user.id, "password_changed", None).await?;

    app.get("/account")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("failedAttempts", 0)
        .has("passwordChangedAt")
        .equals("activity.0.action", "password_changed");

    Ok(())
}

#[laravel::test]
async fn the_account_sits_in_the_console_frame(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    tenants::create(&user, "PT Maju Jaya", "maju-jaya").await?;

    app.get("/account")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("console.user.email", user.email.as_str())
        .equals("console.tenants.0.slug", "maju-jaya")
        .equals("console.tenant", Value::Null);

    Ok(())
}

#[laravel::test]
async fn a_wrong_password_shows_up_on_the_account_it_was_aimed_at(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post("/login")
        .form([("email", user.email.as_str()), ("password", "tebakan-salah")])
        .await;

    app.get("/account")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("failedAttempts", 1)
        .equals("activity.0.action", "login_failed");

    Ok(())
}

/// A tenant with HRMS running, reachable at its launch address, and one employee in it.
async fn employee_of_hrms() -> laravel::Result<(Tenant, User)> {
    let owner = User::factory().create().await?;
    let tenant = tenants::create(&owner, "PT Maju Jaya", "maju-jaya").await?;
    tenants::activate(&tenant, "hrms").await?;
    oauth::link_to_application(client("HRMS").await?, "hrms", Some("http://localhost:4001/")).await?;

    let employee = User::factory().create().await?;
    let membership = tenants::invite(&tenant, &employee.email, Role::Employee).await?;
    tenants::accept(membership, &employee).await?;

    Ok((tenant, employee))
}

#[laravel::test]
async fn the_account_offers_what_one_may_open_before_ever_signing_in_to_it(app: Application) -> laravel::Result<()> {
    let (tenant, employee) = employee_of_hrms().await?;
    access::set(tenant.id, employee.id, "HRMS", access::Level::User).await?;

    app.get("/account")
        .acting_as(&employee)
        .await
        .assert_inertia()
        .has_count("applications", 0)
        .has_count("workspaces", 1)
        .equals("workspaces.0.name", "PT Maju Jaya")
        .has_count("workspaces.0.apps", 1)
        .equals("workspaces.0.apps.0.code", "HRMS")
        .equals("workspaces.0.apps.0.url", "http://localhost:4001/");

    Ok(())
}

#[laravel::test]
async fn applications_without_access_are_not_offered(app: Application) -> laravel::Result<()> {
    let (_, employee) = employee_of_hrms().await?;

    app.get("/account")
        .acting_as(&employee)
        .await
        .assert_inertia()
        .has_count("workspaces", 0);

    Ok(())
}

#[laravel::test]
async fn a_closed_organization_offers_nothing(app: Application) -> laravel::Result<()> {
    let (mut tenant, employee) = employee_of_hrms().await?;
    access::set(tenant.id, employee.id, "HRMS", access::Level::User).await?;
    tenants::close(&mut tenant).await?;

    app.get("/account")
        .acting_as(&employee)
        .await
        .assert_inertia()
        .has_count("workspaces", 0);

    Ok(())
}
