use app::actions::tenants;
use app::mail::TenantInvitation;
use app::models::{Membership, Role, Tenant, User};
use app::tenancy;
use laravel::mail;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;

async fn owner_with_tenant() -> laravel::Result<(User, Tenant)> {
    let user = User::factory().create().await?;
    let tenant = tenants::create(&user, "PT Maju Jaya", "maju-jaya").await?;

    Ok((user, tenant))
}

/// Adds an already accepted member to the tenant.
async fn member(tenant: &Tenant, role: Role) -> laravel::Result<(User, Membership)> {
    let user = User::factory().create().await?;
    let membership = tenants::invite(tenant, &user.email, role).await?;
    let membership = tenants::accept(membership, &user).await?;

    Ok((user, membership))
}

#[laravel::test]
async fn a_user_can_create_a_tenant_and_becomes_its_owner(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post("/tenants")
        .acting_as(&user)
        .form([("name", "PT Maju Jaya"), ("slug", "Maju-Jaya")])
        .await
        .assert_redirect_to("/t/maju-jaya");

    app.assert_database_has("tenants", json!({ "slug": "maju-jaya" })).await;
    app.assert_database_has(
        "memberships",
        json!({ "user_id": user.id, "role": "owner", "status": "active" }),
    )
    .await;
    app.assert_database_has("audit_events", json!({ "action": "tenant_created" }))
        .await;

    Ok(())
}

#[laravel::test]
async fn tenant_slugs_are_unique_and_url_safe(app: Application) -> laravel::Result<()> {
    let (user, _) = owner_with_tenant().await?;

    for slug in ["maju-jaya", "ada spasi", "-awal"] {
        app.post("/tenants")
            .acting_as(&user)
            .form([("name", "Lain"), ("slug", slug)])
            .from("/tenants")
            .await
            .assert_redirect_back_with_errors(&["slug"]);
    }

    app.assert_database_count("tenants", 1).await;

    Ok(())
}

#[laravel::test]
async fn unverified_users_cannot_reach_the_console(app: Application) -> laravel::Result<()> {
    let user = User::factory().unverified().create().await?;

    app.get("/tenants")
        .acting_as(&user)
        .await
        .assert_redirect_to("/verify-email");

    Ok(())
}

#[laravel::test]
async fn outsiders_cannot_tell_a_tenant_exists(app: Application) -> laravel::Result<()> {
    owner_with_tenant().await?;
    let stranger = User::factory().create().await?;

    for path in ["", "/apps", "/companies", "/members", "/audit"] {
        app.get(format!("/t/maju-jaya{path}"))
            .acting_as(&stranger)
            .await
            .assert_not_found();
    }

    app.post("/t/maju-jaya/apps/hrms")
        .acting_as(&stranger)
        .await
        .assert_not_found();
    app.assert_database_count("tenant_applications", 0).await;

    Ok(())
}

#[laravel::test]
async fn the_console_pages_render_for_the_owner(app: Application) -> laravel::Result<()> {
    let (user, _) = owner_with_tenant().await?;

    for (path, component) in [
        ("/tenants", "console/Tenants"),
        ("/t/maju-jaya", "console/Overview"),
        ("/t/maju-jaya/apps", "console/Applications"),
        ("/t/maju-jaya/apps/gams/install-plan", "console/InstallPlan"),
        ("/t/maju-jaya/companies", "console/Companies"),
        ("/t/maju-jaya/members", "console/Members"),
        ("/t/maju-jaya/audit", "console/Audit"),
    ] {
        app.get(path)
            .acting_as(&user)
            .await
            .assert_inertia()
            .component(component);
    }

    Ok(())
}

#[laravel::test]
async fn an_install_plan_lists_prerequisites_in_order(app: Application) -> laravel::Result<()> {
    let (user, _) = owner_with_tenant().await?;

    app.get("/t/maju-jaya/apps/gams/install-plan")
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("plan", 3)
        .equals("plan.0.code", "HRMS")
        .equals("plan.1.code", "FATMS")
        .equals("plan.2.code", "GAMS");

    app.get("/t/maju-jaya/apps/tidak-ada/install-plan")
        .acting_as(&user)
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn activating_an_application_activates_its_prerequisites_once(app: Application) -> laravel::Result<()> {
    let (user, _) = owner_with_tenant().await?;

    for _ in 0..2 {
        app.post("/t/maju-jaya/apps/gams")
            .acting_as(&user)
            .await
            .assert_redirect_to("/t/maju-jaya/apps");
    }

    app.assert_database_count("tenant_applications", 3).await;

    Ok(())
}

#[laravel::test]
async fn an_application_others_depend_on_cannot_be_disabled(app: Application) -> laravel::Result<()> {
    let (user, tenant) = owner_with_tenant().await?;
    tenants::activate(&tenant, "gams").await?;

    app.delete("/t/maju-jaya/apps/hrms")
        .acting_as(&user)
        .from("/t/maju-jaya/apps")
        .await
        .assert_redirect_back_with_errors(&["application"]);

    app.assert_database_has(
        "tenant_applications",
        json!({ "app_code": "HRMS", "disabled_at": null }),
    )
    .await;

    app.delete("/t/maju-jaya/apps/gams")
        .acting_as(&user)
        .await
        .assert_redirect();

    // Disabling keeps the record.
    app.assert_database_count("tenant_applications", 3).await;
    app.assert_database_missing(
        "tenant_applications",
        json!({ "app_code": "GAMS", "disabled_at": null }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn plain_members_can_look_but_not_manage(app: Application) -> laravel::Result<()> {
    let (_, tenant) = owner_with_tenant().await?;
    let (user, _) = member(&tenant, Role::Member).await?;

    app.get("/t/maju-jaya").acting_as(&user).await.assert_ok();
    app.post("/t/maju-jaya/apps/hrms")
        .acting_as(&user)
        .await
        .assert_forbidden();
    app.post("/t/maju-jaya/companies")
        .acting_as(&user)
        .form([("code", "MJ"), ("name", "Maju Jaya")])
        .await
        .assert_forbidden();
    app.get("/t/maju-jaya/audit").acting_as(&user).await.assert_forbidden();

    Ok(())
}

#[laravel::test]
async fn companies_keep_their_code_and_can_have_branches(app: Application) -> laravel::Result<()> {
    let (user, _) = owner_with_tenant().await?;

    app.post("/t/maju-jaya/companies")
        .acting_as(&user)
        .form([("code", "mj"), ("name", "PT Maju Jaya")])
        .await
        .assert_redirect();

    let tenant = Tenant::first_where(Tenant::slug.eq("maju-jaya"))
        .await?
        .expect("the tenant");
    let database = tenancy::connection(&tenant, tenancy::CORE).await?;
    let company = tenancy::on_core(&tenant, async || app::models::Company::query().first_or_fail().await).await?;

    app.put(format!("/t/maju-jaya/companies/{}", company.id))
        .acting_as(&user)
        .form([("code", "LAIN"), ("name", "PT Maju Terus")])
        .await
        .assert_redirect();
    app.assert_database_has("companies", json!({ "code": "MJ", "name": "PT Maju Terus" }))
        .connection(&database)
        .await;

    app.post(format!("/t/maju-jaya/companies/{}/branches", company.id))
        .acting_as(&user)
        .form([("name", "Cabang Surabaya")])
        .await
        .assert_redirect();
    app.assert_database_has("branches", json!({ "company_id": company.id }))
        .connection(&database)
        .await;

    app.post(format!("/t/maju-jaya/companies/{}/archive", company.id))
        .acting_as(&user)
        .await
        .assert_redirect();
    app.assert_database_missing("companies", json!({ "id": company.id, "archived_at": null }))
        .connection(&database)
        .await;

    Ok(())
}

#[laravel::test]
async fn another_tenants_company_cannot_be_reached_through_this_one(app: Application) -> laravel::Result<()> {
    let (user, _) = owner_with_tenant().await?;
    let other = User::factory().create().await?;
    let other_tenant = tenants::create(&other, "PT Lain", "pt-lain").await?;
    let company = tenants::add_company(&other_tenant, "LN", "PT Lain").await?;

    app.put(format!("/t/maju-jaya/companies/{}", company.id))
        .acting_as(&user)
        .form([("name", "Diambil")])
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn invited_people_join_after_accepting(app: Application) -> laravel::Result<()> {
    let (owner, _) = owner_with_tenant().await?;
    let invitee = User::factory().create().await?;
    let mail = mail::fake();

    app.post("/t/maju-jaya/members")
        .acting_as(&owner)
        .form([("email", invitee.email.as_str()), ("role", "admin")])
        .await
        .assert_redirect();

    mail.assert_queued_where::<TenantInvitation>(|email| email.has_to(&invitee.email));
    app.get("/t/maju-jaya").acting_as(&invitee).await.assert_not_found();

    let membership = Membership::first_where(Membership::email.eq(&invitee.email))
        .await?
        .expect("an invitation");

    app.put(format!("/invitations/{}", membership.id))
        .acting_as(&invitee)
        .await
        .assert_redirect_to("/t/maju-jaya");
    app.get("/t/maju-jaya").acting_as(&invitee).await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn nobody_can_accept_someone_elses_invitation(app: Application) -> laravel::Result<()> {
    let (_, tenant) = owner_with_tenant().await?;
    let membership = tenants::invite(&tenant, "orang@example.com", Role::Admin).await?;
    let stranger = User::factory().create().await?;

    app.put(format!("/invitations/{}", membership.id))
        .acting_as(&stranger)
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn the_last_owner_cannot_be_removed_or_suspended(app: Application) -> laravel::Result<()> {
    let (owner, _) = owner_with_tenant().await?;
    let membership = Membership::query().first_or_fail().await?;
    let path = format!("/t/maju-jaya/members/{}", membership.id);

    app.delete(&path)
        .acting_as(&owner)
        .from("/t/maju-jaya/members")
        .await
        .assert_redirect_back_with_errors(&["member"]);
    app.post(format!("{path}/suspension"))
        .acting_as(&owner)
        .from("/t/maju-jaya/members")
        .await
        .assert_redirect_back_with_errors(&["member"]);
    app.put(&path)
        .acting_as(&owner)
        .form([("role", "member")])
        .from("/t/maju-jaya/members")
        .await
        .assert_redirect_back_with_errors(&["member"]);

    app.assert_database_has("memberships", json!({ "role": "owner", "status": "active" }))
        .await;

    Ok(())
}

#[laravel::test]
async fn admins_cannot_touch_owners_or_make_new_ones(app: Application) -> laravel::Result<()> {
    let (_, tenant) = owner_with_tenant().await?;
    let owner_membership = Membership::query().first_or_fail().await?;
    let (admin, admin_membership) = member(&tenant, Role::Admin).await?;

    app.delete(format!("/t/maju-jaya/members/{}", owner_membership.id))
        .acting_as(&admin)
        .await
        .assert_forbidden();
    app.put(format!("/t/maju-jaya/members/{}", admin_membership.id))
        .acting_as(&admin)
        .form([("role", "owner")])
        .await
        .assert_forbidden();
    app.post("/t/maju-jaya/members")
        .acting_as(&admin)
        .form([("email", "baru@example.com"), ("role", "owner")])
        .await
        .assert_forbidden();

    Ok(())
}

#[laravel::test]
async fn suspended_members_lose_access_until_restored(app: Application) -> laravel::Result<()> {
    let (owner, tenant) = owner_with_tenant().await?;
    let (user, membership) = member(&tenant, Role::Member).await?;
    let suspension = format!("/t/maju-jaya/members/{}/suspension", membership.id);

    app.post(&suspension).acting_as(&owner).await.assert_redirect();
    app.get("/t/maju-jaya").acting_as(&user).await.assert_not_found();

    app.delete(&suspension).acting_as(&owner).await.assert_redirect();
    app.get("/t/maju-jaya").acting_as(&user).await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn the_audit_trail_names_every_application_an_activation_turned_on(app: Application) -> laravel::Result<()> {
    let (user, _) = owner_with_tenant().await?;

    for _ in 0..2 {
        app.post("/t/maju-jaya/apps/gams")
            .acting_as(&user)
            .await
            .assert_redirect();
    }

    app.assert_database_has(
        "audit_events",
        json!({ "action": "application_activated", "target": "HRMS, FATMS, GAMS" }),
    )
    .await;
    // Repeating it changed nothing, so there is nothing more to record.
    app.assert_database_count("audit_events", 1).await;

    Ok(())
}

#[laravel::test]
async fn nobody_can_suspend_themselves(app: Application) -> laravel::Result<()> {
    let (_, tenant) = owner_with_tenant().await?;
    let (second_owner, membership) = member(&tenant, Role::Owner).await?;

    app.post(format!("/t/maju-jaya/members/{}/suspension", membership.id))
        .acting_as(&second_owner)
        .from("/t/maju-jaya/members")
        .await
        .assert_redirect_back_with_errors(&["member"]);

    Ok(())
}

#[laravel::test]
async fn the_overview_sums_up_the_tenant(app: Application) -> laravel::Result<()> {
    let (owner, tenant) = owner_with_tenant().await?;
    member(&tenant, Role::Member).await?;
    tenants::invite(&tenant, "baru@example.com", Role::Admin).await?;
    app.post("/t/maju-jaya/companies")
        .acting_as(&owner)
        .form([("code", "MJ"), ("name", "PT Maju Jaya Abadi")])
        .await
        .assert_redirect();

    app.get("/t/maju-jaya")
        .acting_as(&owner)
        .await
        .assert_inertia()
        .component("console/Overview")
        .equals("companies", 1)
        .equals("branches", 0)
        .equals("members", 2)
        .equals("invited", 1)
        .equals("catalog", 9)
        .has_count("team", 3)
        .equals("activity.0.action", "company_created")
        .equals("activity.0.actor", owner.name.as_str())
        .has_count("trend.at", 1)
        .equals("coverage.0.group", "fondasi")
        .equals("coverage.0.active", 0)
        .equals("coverage.0.total", 2)
        .has_count("expiring", 0);

    // The chart looks back three months.
    app.travel(89.days());
    app.get("/t/maju-jaya")
        .acting_as(&owner)
        .await
        .assert_inertia()
        .has_count("trend.at", 1);

    app.travel(2.days());
    app.get("/t/maju-jaya")
        .acting_as(&owner)
        .await
        .assert_inertia()
        .has_count("trend.at", 0);

    Ok(())
}

#[laravel::test]
async fn plain_members_get_no_activity_or_billing_figures(app: Application) -> laravel::Result<()> {
    let (_, tenant) = owner_with_tenant().await?;
    let (plain, _) = member(&tenant, Role::Member).await?;

    app.get("/t/maju-jaya")
        .acting_as(&plain)
        .await
        .assert_inertia()
        .equals("activity", None::<u8>)
        .equals("unpaidInvoices", None::<u8>)
        .equals("trend", None::<u8>)
        .equals("expiring", None::<u8>);

    Ok(())
}

#[laravel::test]
async fn the_tenant_list_shows_how_big_each_tenant_is(app: Application) -> laravel::Result<()> {
    let (owner, tenant) = owner_with_tenant().await?;
    member(&tenant, Role::Member).await?;

    app.get("/tenants")
        .acting_as(&owner)
        .await
        .assert_inertia()
        .equals("sizes.maju-jaya.members", 2)
        .equals("sizes.maju-jaya.applications", 0);

    Ok(())
}
