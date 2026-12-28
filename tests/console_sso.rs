use app::actions::{oauth, tenants};
use app::models::{OauthClient, User};
use laravel::testing::prelude::*;

const CALLBACK: &str = "http://localhost:4001/callback";
const CHALLENGE: &str = "LzjCfu77wucHwNSyuMH7FPT8JHOaJjbqhPDwuGTIZ0s";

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

#[laravel::test]
async fn an_application_is_closed_to_users_whose_tenant_has_not_activated_it(app: Application) -> laravel::Result<()> {
    let client = hrms_client().await?;
    let user = User::factory().create().await?;
    tenants::create(&user, "PT Maju Jaya", "maju-jaya").await?;

    let response = app.get(authorize_url(&client)).acting_as(&user).await;

    assert!(response.header("location").unwrap().contains("error=access_denied"));
    app.assert_database_count("oauth_codes", 0).await;

    Ok(())
}

#[laravel::test]
async fn userinfo_lists_the_tenants_that_grant_the_application(app: Application) -> laravel::Result<()> {
    let client = hrms_client().await?;
    let user = User::factory().create().await?;
    let tenant = tenants::create(&user, "PT Maju Jaya", "maju-jaya").await?;
    tenants::create(&user, "PT Tanpa HRMS", "tanpa-hrms").await?;
    tenants::activate(&tenant, "hrms").await?;

    let response = app.get(authorize_url(&client)).acting_as(&user).await;
    assert!(response.header("location").unwrap().contains("code="));

    let tokens = oauth::issue_tokens(client.id, user.id).await?;

    app.get("/api/oauth/userinfo")
        .token(&tokens.access_token)
        .await
        .assert_ok()
        .assert_json_count_at("tenants", 1)
        .assert_json_path("tenants.0.slug", "maju-jaya")
        .assert_json_path("tenants.0.role", "owner");

    tenants::deactivate(&tenant, "hrms").await?;

    app.get("/api/oauth/userinfo")
        .token(&tokens.access_token)
        .await
        .assert_unauthorized();

    Ok(())
}

#[laravel::test]
async fn a_refresh_token_stops_working_when_access_is_lost(app: Application) -> laravel::Result<()> {
    let (client, secret) = oauth::register_client("HRMS", &[CALLBACK.to_owned()], None, true).await?;
    let client = oauth::link_to_application(client, "hrms", None).await?;
    let secret = secret.expect("a confidential client");
    let user = User::factory().create().await?;
    let tenant = tenants::create(&user, "PT Maju Jaya", "maju-jaya").await?;
    tenants::activate(&tenant, "hrms").await?;
    let tokens = oauth::issue_tokens(client.id, user.id).await?;
    tenants::deactivate(&tenant, "hrms").await?;

    app.post("/api/oauth/token")
        .form([
            ("grant_type", "refresh_token"),
            ("client_id", client.client_id.as_str()),
            ("client_secret", secret.as_str()),
            ("refresh_token", tokens.refresh_token.as_str()),
        ])
        .await
        .assert_status(400)
        .assert_json_path("error", "invalid_grant");

    Ok(())
}

#[laravel::test]
async fn retrying_a_refused_refresh_token_does_not_end_later_sign_ins(app: Application) -> laravel::Result<()> {
    let (client, secret) = oauth::register_client("HRMS", &[CALLBACK.to_owned()], None, true).await?;
    let client = oauth::link_to_application(client, "hrms", None).await?;
    let secret = secret.expect("a confidential client");
    let user = User::factory().create().await?;
    let tenant = tenants::create(&user, "PT Maju Jaya", "maju-jaya").await?;
    tenants::activate(&tenant, "hrms").await?;
    let refused = oauth::issue_tokens(client.id, user.id).await?;
    let refresh = || {
        app.post("/api/oauth/token").form([
            ("grant_type", "refresh_token"),
            ("client_id", client.client_id.as_str()),
            ("client_secret", secret.as_str()),
            ("refresh_token", refused.refresh_token.as_str()),
        ])
    };

    tenants::deactivate(&tenant, "hrms").await?;
    refresh().await.assert_status(400);
    tenants::activate(&tenant, "hrms").await?;
    let later = oauth::issue_tokens(client.id, user.id).await?;
    refresh().await.assert_status(400);

    app.get("/api/oauth/userinfo")
        .token(&later.access_token)
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test]
async fn the_overview_launches_only_active_applications(app: Application) -> laravel::Result<()> {
    hrms_client().await?;
    let user = User::factory().create().await?;
    let tenant = tenants::create(&user, "PT Maju Jaya", "maju-jaya").await?;

    app.get("/t/maju-jaya")
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("launcher", 0);

    tenants::activate(&tenant, "hrms").await?;

    app.get("/t/maju-jaya")
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("launcher", 1)
        .equals("launcher.0.code", "HRMS")
        .equals("launcher.0.url", "http://localhost:4001/");

    Ok(())
}

#[laravel::test]
async fn a_client_can_be_linked_to_an_application_from_the_console(app: Application) -> laravel::Result<()> {
    app.command(
        "sso:client HRMS --redirect http://localhost:4001/callback --app hrms --launch-url http://localhost:4001/",
    )
    .await
    .assert_successful();

    app.assert_database_has("oauth_clients", json!({ "app_code": "HRMS" }))
        .await;

    app.command("sso:client Salah --redirect http://localhost:4001/callback --app tidak-ada")
        .await
        .assert_failed();
    app.assert_database_count("oauth_clients", 1).await;

    Ok(())
}
