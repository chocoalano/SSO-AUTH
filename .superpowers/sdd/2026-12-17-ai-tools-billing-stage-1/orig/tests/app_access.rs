use app::actions::{oauth, tenants};
use app::models::{Membership, OauthClient, Role, Tenant, User};
use app::support::catalog::Catalog;
use laravel::testing::prelude::*;

const CALLBACK: &str = "http://localhost:4001/callback";
const CHALLENGE: &str = "LzjCfu77wucHwNSyuMH7FPT8JHOaJjbqhPDwuGTIZ0s";

/// A tenant that has activated HRMS, with its owner.
async fn tenant_with_hrms() -> laravel::Result<(User, Tenant)> {
    let owner = User::factory().create().await?;
    let tenant = tenants::create(&owner, "PT Maju Jaya", "maju-jaya").await?;
    tenants::activate(&tenant, "hrms").await?;

    Ok((owner, tenant))
}

async fn member(tenant: &Tenant, role: Role) -> laravel::Result<(User, Membership)> {
    let user = User::factory().create().await?;
    let membership = tenants::invite(tenant, &user.email, role).await?;
    let membership = tenants::accept(membership, &user).await?;

    Ok((user, membership))
}

async fn hrms_client() -> laravel::Result<OauthClient> {
    let (client, _) = oauth::register_client("HRMS", &[CALLBACK.to_owned()], None, true).await?;

    oauth::link_to_application(client, "hrms", Some("http://localhost:4001/")).await
}

fn authorize_url(client: &OauthClient) -> String {
    format!(
        "/oauth/authorize?response_type=code&client_id={}&redirect_uri={CALLBACK}&state=abc123&code_challenge={CHALLENGE}&code_challenge_method=S256",
        client.client_id
    )
}

fn access_url(membership: &Membership, app: &str) -> String {
    format!("/t/maju-jaya/members/{}/apps/{app}", membership.id)
}

#[laravel::test]
async fn owners_are_admins_of_what_the_tenant_activates(app: Application) -> laravel::Result<()> {
    let client = hrms_client().await?;
    let (owner, _) = tenant_with_hrms().await?;
    let tokens = oauth::issue_tokens(client.id, owner.id).await?;

    app.get("/api/oauth/userinfo")
        .token(&tokens.access_token)
        .await
        .assert_ok()
        .assert_json_path("tenants.0.app_role", "admin")
        .assert_json_path("tenants.0.permissions", json!(["hrms.access", "hrms.manage"]));

    Ok(())
}

#[laravel::test]
async fn a_member_without_access_is_turned_away(app: Application) -> laravel::Result<()> {
    let client = hrms_client().await?;
    let (_, tenant) = tenant_with_hrms().await?;
    let (user, _) = member(&tenant, Role::Member).await?;

    let response = app.get(authorize_url(&client)).acting_as(&user).await;

    assert!(response.header("location").unwrap().contains("error=access_denied"));
    app.assert_database_count("oauth_codes", 0).await;

    Ok(())
}

#[laravel::test]
async fn giving_access_opens_the_application_and_taking_it_back_closes_it(app: Application) -> laravel::Result<()> {
    let client = hrms_client().await?;
    let (owner, tenant) = tenant_with_hrms().await?;
    let (user, membership) = member(&tenant, Role::Member).await?;

    app.put(access_url(&membership, "hrms"))
        .acting_as(&owner)
        .form([("level", "user")])
        .from("/t/maju-jaya/members")
        .await
        .assert_redirect_to("/t/maju-jaya/members");

    let response = app.get(authorize_url(&client)).acting_as(&user).await;
    assert!(response.header("location").unwrap().contains("code="));

    let tokens = oauth::issue_tokens(client.id, user.id).await?;
    app.get("/api/oauth/userinfo")
        .token(&tokens.access_token)
        .await
        .assert_ok()
        .assert_json_path("tenants.0.app_role", "user")
        .assert_json_path("tenants.0.permissions", json!(["hrms.access"]));
    app.assert_database_has("audit_events", json!({ "action": "app_access_changed" }))
        .await;

    app.put(access_url(&membership, "hrms"))
        .acting_as(&owner)
        .form([("level", "none")])
        .await;

    app.get("/api/oauth/userinfo")
        .token(&tokens.access_token)
        .await
        .assert_unauthorized();

    Ok(())
}

#[laravel::test]
async fn access_in_one_tenant_does_not_open_another(app: Application) -> laravel::Result<()> {
    let client = hrms_client().await?;
    let (_, tenant) = tenant_with_hrms().await?;
    let (user, _) = member(&tenant, Role::Owner).await?;
    let other = tenants::create(&user, "PT Lain", "lain").await?;
    tenants::activate(&other, "hrms").await?;
    let tokens = oauth::issue_tokens(client.id, user.id).await?;

    // An owner who joined after the activation has no access in the first tenant.
    app.get("/api/oauth/userinfo")
        .token(&tokens.access_token)
        .await
        .assert_ok()
        .assert_json_count_at("tenants", 1)
        .assert_json_path("tenants.0.slug", "lain");

    Ok(())
}

#[laravel::test]
async fn only_managers_change_access_and_only_owners_change_an_owners(app: Application) -> laravel::Result<()> {
    let (owner, tenant) = tenant_with_hrms().await?;
    let (admin, _) = member(&tenant, Role::Admin).await?;
    let (plain, membership) = member(&tenant, Role::Member).await?;
    let stranger = User::factory().create().await?;
    let owners = Membership::first_where(Membership::user_id.eq(owner.id))
        .await?
        .unwrap();

    app.put(access_url(&membership, "hrms"))
        .acting_as(&plain)
        .form([("level", "admin")])
        .await
        .assert_forbidden();
    app.put(access_url(&owners, "hrms"))
        .acting_as(&admin)
        .form([("level", "none")])
        .await
        .assert_forbidden();
    app.put(access_url(&membership, "hrms"))
        .acting_as(&stranger)
        .form([("level", "admin")])
        .await
        .assert_not_found();

    assert!(tenants::granting(plain.id, "HRMS").await?.is_empty());
    assert!(!tenants::granting(owner.id, "HRMS").await?.is_empty());

    Ok(())
}

#[laravel::test]
async fn access_is_only_given_to_accepted_members_for_activated_applications(app: Application) -> laravel::Result<()> {
    let (owner, tenant) = tenant_with_hrms().await?;
    let (_, membership) = member(&tenant, Role::Member).await?;
    let invited = tenants::invite(&tenant, "baru@example.com", Role::Member).await?;

    for (url, field) in [
        (access_url(&membership, "gams"), "application"),
        (access_url(&invited, "hrms"), "member"),
    ] {
        app.put(url)
            .acting_as(&owner)
            .form([("level", "user")])
            .from("/t/maju-jaya/members")
            .await
            .assert_redirect_back_with_errors(&[field]);
    }

    app.put(access_url(&membership, "hrms"))
        .acting_as(&owner)
        .form([("level", "owner")])
        .from("/t/maju-jaya/members")
        .await
        .assert_redirect_back_with_errors(&["level"]);

    Ok(())
}

#[laravel::test]
async fn removing_a_member_removes_their_access(app: Application) -> laravel::Result<()> {
    let (owner, tenant) = tenant_with_hrms().await?;
    let (user, membership) = member(&tenant, Role::Member).await?;
    app.put(access_url(&membership, "hrms"))
        .acting_as(&owner)
        .form([("level", "user")])
        .await;
    app.assert_database_has("model_has_roles", json!({ "model_id": user.id }))
        .await;

    app.delete(format!("/t/maju-jaya/members/{}", membership.id))
        .acting_as(&owner)
        .await;

    app.assert_database_missing("model_has_roles", json!({ "model_id": user.id }))
        .await;

    Ok(())
}

#[laravel::test]
async fn the_console_shows_who_has_access_and_launches_only_your_own(app: Application) -> laravel::Result<()> {
    let (owner, tenant) = tenant_with_hrms().await?;
    let (user, _) = member(&tenant, Role::Member).await?;

    app.get("/t/maju-jaya/members")
        .acting_as(&owner)
        .await
        .assert_inertia()
        .equals("applications", json!(["HRMS"]))
        .equals("members.0.access", json!({ "HRMS": "admin" }))
        .equals("members.1.access", json!({}));

    app.get("/t/maju-jaya")
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("launcher", 0);

    Ok(())
}

#[laravel::test]
async fn every_catalog_application_has_its_access_roles(app: Application) -> laravel::Result<()> {
    for business in Catalog::load().await?.all() {
        let code = business.code.to_lowercase();

        for level in ["user", "admin"] {
            app.assert_database_has("roles", json!({ "name": format!("{code}.{level}"), "team_id": null }))
                .await;
        }
    }

    Ok(())
}
