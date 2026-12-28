use app::actions::tenants;
use app::models::{Membership, Role, Tenant, User};
use laravel::testing::prelude::*;

async fn tenant_owned(slug: &str) -> laravel::Result<(User, Tenant)> {
    let owner = User::factory().create().await?;
    let tenant = tenants::create(&owner, "PT Maju Jaya", slug).await?;

    Ok((owner, tenant))
}

async fn member(tenant: &Tenant, role: Role) -> laravel::Result<(User, Membership)> {
    let user = User::factory().create().await?;
    let membership = tenants::invite(tenant, &user.email, role).await?;
    let membership = tenants::accept(membership, &user).await?;

    Ok((user, membership))
}

#[laravel::test]
async fn an_employee_cannot_open_any_console_page(app: Application) -> laravel::Result<()> {
    let (_, tenant) = tenant_owned("maju-jaya").await?;
    let (employee, _) = member(&tenant, Role::Employee).await?;

    for path in ["", "/apps", "/companies", "/members", "/audit", "/billing"] {
        app.get(format!("/t/maju-jaya{path}"))
            .acting_as(&employee)
            .await
            .assert_forbidden();
    }

    Ok(())
}

#[laravel::test]
async fn an_employee_only_account_lands_on_the_account_page(app: Application) -> laravel::Result<()> {
    let (_, tenant) = tenant_owned("maju-jaya").await?;
    let (employee, _) = member(&tenant, Role::Employee).await?;

    app.get("/tenants")
        .acting_as(&employee)
        .await
        .assert_redirect_to("/account");

    // A waiting invitation has to be seen, and a place in another organization has a console.
    let (_, other) = tenant_owned("sinar-baru").await?;
    let invitation = tenants::invite(&other, &employee.email, Role::Member).await?;
    app.get("/tenants").acting_as(&employee).await.assert_ok();

    tenants::accept(invitation, &employee).await?;
    app.get("/tenants")
        .acting_as(&employee)
        .await
        .assert_inertia()
        .component("console/Tenants")
        .has_count("console.tenants", 1)
        .equals("console.tenants.0.slug", "sinar-baru");

    Ok(())
}

#[laravel::test]
async fn an_employee_accepting_an_invitation_lands_on_the_account_page(app: Application) -> laravel::Result<()> {
    let (_, tenant) = tenant_owned("maju-jaya").await?;
    let user = User::factory().create().await?;
    let invitation = tenants::invite(&tenant, &user.email, Role::Employee).await?;

    app.put(format!("/invitations/{}", invitation.id))
        .acting_as(&user)
        .await
        .assert_redirect_to("/account");

    Ok(())
}

#[laravel::test]
async fn only_managers_see_employees_in_the_member_list(app: Application) -> laravel::Result<()> {
    let (owner, tenant) = tenant_owned("maju-jaya").await?;
    let (plain, _) = member(&tenant, Role::Member).await?;
    let (employee, _) = member(&tenant, Role::Employee).await?;

    app.get("/t/maju-jaya/members")
        .acting_as(&owner)
        .await
        .assert_inertia()
        .has_count("members", 2)
        .has_count("employees", 1)
        .equals("employees.0.email", employee.email.as_str());

    app.get("/t/maju-jaya/members")
        .acting_as(&plain)
        .await
        .assert_inertia()
        .has_count("members", 2)
        .equals("employees", json!(null));

    Ok(())
}

#[laravel::test]
async fn the_console_neither_invites_nor_demotes_anyone_to_employee(app: Application) -> laravel::Result<()> {
    let (owner, tenant) = tenant_owned("maju-jaya").await?;
    let (_, membership) = member(&tenant, Role::Member).await?;

    app.post("/t/maju-jaya/members")
        .acting_as(&owner)
        .form([("email", "baru@example.com"), ("role", "employee")])
        .from("/t/maju-jaya/members")
        .await
        .assert_redirect_back_with_errors(&["role"]);
    app.put(format!("/t/maju-jaya/members/{}", membership.id))
        .acting_as(&owner)
        .form([("role", "employee")])
        .from("/t/maju-jaya/members")
        .await
        .assert_redirect_back_with_errors(&["role"]);

    app.assert_database_missing("memberships", json!({ "email": "baru@example.com" }))
        .await;
    app.assert_database_has("memberships", json!({ "id": membership.id, "role": "member" }))
        .await;

    Ok(())
}

#[laravel::test]
async fn a_manager_can_raise_an_employee_to_member(app: Application) -> laravel::Result<()> {
    let (owner, tenant) = tenant_owned("maju-jaya").await?;
    let (_, membership) = member(&tenant, Role::Employee).await?;

    app.put(format!("/t/maju-jaya/members/{}", membership.id))
        .acting_as(&owner)
        .form([("role", "member")])
        .await
        .assert_redirect();

    app.assert_database_has("memberships", json!({ "id": membership.id, "role": "member" }))
        .await;

    Ok(())
}

#[laravel::test]
async fn the_overview_counts_employees_apart(app: Application) -> laravel::Result<()> {
    let (owner, tenant) = tenant_owned("maju-jaya").await?;
    member(&tenant, Role::Member).await?;
    member(&tenant, Role::Employee).await?;
    tenants::invite(&tenant, "baru@example.com", Role::Employee).await?;

    app.get("/t/maju-jaya")
        .acting_as(&owner)
        .await
        .assert_inertia()
        .equals("members", 2)
        .equals("invited", 0)
        .equals("employees", 2)
        .has_count("team", 2);

    app.get("/tenants")
        .acting_as(&owner)
        .await
        .assert_inertia()
        .equals("sizes.maju-jaya.members", 2);

    Ok(())
}
