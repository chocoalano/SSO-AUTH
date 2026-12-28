use app::actions::oauth;
use app::models::{OauthClient, User};
use laravel::testing::prelude::*;

const VERIFIER: &str = "verifier-yang-cukup-panjang-untuk-pkce-1234567890";
const CHALLENGE: &str = "LzjCfu77wucHwNSyuMH7FPT8JHOaJjbqhPDwuGTIZ0s";
const CALLBACK: &str = "http://localhost:4001/callback";
const SIGNED_OUT: &str = "http://localhost:4001/";

async fn client() -> laravel::Result<(OauthClient, String)> {
    let (client, secret) = oauth::register_client("HRMS", &[CALLBACK.to_owned()], Some(SIGNED_OUT), true).await?;

    Ok((client, secret.expect("a confidential client has a secret")))
}

fn authorize_url(client: &OauthClient) -> String {
    format!(
        "/oauth/authorize?response_type=code&client_id={}&redirect_uri={CALLBACK}&state=abc%26123&code_challenge={CHALLENGE}&code_challenge_method=S256",
        client.client_id
    )
}

async fn authorize(app: &Application, client: &OauthClient, user: &User) -> String {
    let response = app.get(authorize_url(client)).acting_as(user).await;
    let location = response.header("location").expect("a redirect to the client");

    assert!(location.starts_with(&format!("{CALLBACK}?code=")), "{location}");
    assert!(location.ends_with("&state=abc%26123"), "{location}");

    location
        .split_once("code=")
        .and_then(|(_, rest)| rest.split('&').next())
        .expect("a code")
        .to_owned()
}

async fn exchange(app: &Application, client: &OauthClient, secret: &str, code: &str) -> laravel::testing::TestResponse {
    app.post("/api/oauth/token")
        .form([
            ("grant_type", "authorization_code"),
            ("client_id", client.client_id.as_str()),
            ("client_secret", secret),
            ("redirect_uri", CALLBACK),
            ("code", code),
            ("code_verifier", VERIFIER),
        ])
        .await
}

async fn refresh(app: &Application, client: &OauthClient, secret: &str, token: &str) -> laravel::testing::TestResponse {
    app.post("/api/oauth/token")
        .form([
            ("grant_type", "refresh_token"),
            ("client_id", client.client_id.as_str()),
            ("client_secret", secret),
            ("refresh_token", token),
        ])
        .await
}

/// Signs the user in to a new client, returning the access and refresh tokens.
async fn sign_in(app: &Application, user: &User) -> laravel::Result<(OauthClient, String, String, String)> {
    let (client, secret) = client().await?;
    let code = authorize(app, &client, user).await;
    let tokens = exchange(app, &client, &secret, &code).await.json();

    Ok((
        client,
        secret,
        tokens["access_token"].as_str().expect("an access token").to_owned(),
        tokens["refresh_token"].as_str().expect("a refresh token").to_owned(),
    ))
}

#[laravel::test]
async fn guests_are_sent_to_log_in_first(app: Application) -> laravel::Result<()> {
    let (client, _) = client().await?;

    app.get(authorize_url(&client)).await.assert_redirect_to("/login");

    Ok(())
}

#[laravel::test]
async fn unverified_users_must_verify_before_reaching_an_application(app: Application) -> laravel::Result<()> {
    let (client, _) = client().await?;
    let user = User::factory().unverified().create().await?;

    app.get(authorize_url(&client))
        .acting_as(&user)
        .await
        .assert_redirect_to("/verify-email");

    app.assert_database_count("oauth_codes", 0).await;

    Ok(())
}

#[laravel::test]
async fn an_unregistered_redirect_uri_is_never_redirected_to(app: Application) -> laravel::Result<()> {
    let (client, _) = client().await?;
    let user = User::factory().create().await?;
    let url = authorize_url(&client).replace(CALLBACK, "http://evil.example/callback");

    app.get(url)
        .acting_as(&user)
        .await
        .assert_bad_request()
        .assert_header_missing("location");

    Ok(())
}

#[laravel::test]
async fn pkce_is_required(app: Application) -> laravel::Result<()> {
    let (client, _) = client().await?;
    let user = User::factory().create().await?;
    let url = authorize_url(&client).replace("&code_challenge_method=S256", "&code_challenge_method=plain");

    let response = app.get(url).acting_as(&user).await;

    assert!(response.header("location").unwrap().contains("error=invalid_request"));
    app.assert_database_count("oauth_codes", 0).await;

    Ok(())
}

#[laravel::test]
async fn a_code_is_exchanged_for_tokens_that_identify_the_user(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let user = User::find_or_fail(user.id).await?;
    let (_, _, access, _) = sign_in(&app, &user).await?;

    app.get("/api/oauth/userinfo")
        .token(&access)
        .await
        .assert_ok()
        .assert_json(json!({
            "sub": user.public_id.to_string(),
            "name": user.name,
            "email": user.email,
            "email_verified": true,
        }));

    Ok(())
}

#[laravel::test]
async fn userinfo_rejects_unknown_and_expired_tokens(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let (_, _, access, _) = sign_in(&app, &user).await?;

    app.get("/api/oauth/userinfo")
        .token("bukan-token")
        .await
        .assert_unauthorized();

    app.travel(16.minutes());

    app.get("/api/oauth/userinfo")
        .token(&access)
        .await
        .assert_unauthorized();

    Ok(())
}

#[laravel::test]
async fn the_client_secret_and_pkce_verifier_must_match(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let (client, secret) = client().await?;
    let code = authorize(&app, &client, &user).await;

    exchange(&app, &client, "salah", &code)
        .await
        .assert_unauthorized()
        .assert_json_path("error", "invalid_client");

    app.post("/api/oauth/token")
        .form([
            ("grant_type", "authorization_code"),
            ("client_id", client.client_id.as_str()),
            ("client_secret", secret.as_str()),
            ("redirect_uri", CALLBACK),
            ("code", code.as_str()),
            ("code_verifier", "verifier-lain-yang-juga-cukup-panjang-0987654321"),
        ])
        .await
        .assert_bad_request()
        .assert_json_path("error", "invalid_grant");

    Ok(())
}

#[laravel::test]
async fn an_expired_code_is_rejected(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let (client, secret) = client().await?;
    let code = authorize(&app, &client, &user).await;

    app.travel(61.seconds());

    exchange(&app, &client, &secret, &code)
        .await
        .assert_bad_request()
        .assert_json_path("error", "invalid_grant");

    Ok(())
}

#[laravel::test]
async fn replaying_a_code_revokes_the_tokens_it_issued(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let (client, secret) = client().await?;
    let code = authorize(&app, &client, &user).await;
    let tokens = exchange(&app, &client, &secret, &code).await.json();

    exchange(&app, &client, &secret, &code).await.assert_bad_request();

    app.get("/api/oauth/userinfo")
        .token(tokens["access_token"].as_str().unwrap())
        .await
        .assert_unauthorized();

    Ok(())
}

#[laravel::test]
async fn a_refresh_token_works_once_and_reuse_revokes_everything(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let (client, secret, _, first) = sign_in(&app, &user).await?;

    let rotated = refresh(&app, &client, &secret, &first).await.json();
    let access = rotated["access_token"].as_str().unwrap();

    app.get("/api/oauth/userinfo").token(access).await.assert_ok();

    refresh(&app, &client, &secret, &first)
        .await
        .assert_bad_request()
        .assert_json_path("error", "invalid_grant");

    app.get("/api/oauth/userinfo").token(access).await.assert_unauthorized();

    Ok(())
}

#[laravel::test]
async fn a_refresh_token_from_before_a_logout_does_not_end_the_next_sign_in(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let (client, secret, _, before_logout) = sign_in(&app, &user).await?;
    app.post("/logout").acting_as(&user).await.assert_redirect();
    let code = authorize(&app, &client, &user).await;
    let tokens = exchange(&app, &client, &secret, &code).await.json();

    refresh(&app, &client, &secret, &before_logout)
        .await
        .assert_bad_request()
        .assert_json_path("error", "invalid_grant");

    app.get("/api/oauth/userinfo")
        .token(tokens["access_token"].as_str().unwrap())
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test]
async fn pruning_removes_only_what_can_no_longer_be_used(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let (client, secret, _, rotated) = sign_in(&app, &user).await?;
    refresh(&app, &client, &secret, &rotated).await.assert_ok();

    // A rotated token stays while it could still betray a thief.
    app.travel(29.days());
    oauth::prune_expired().await?;
    app.assert_database_count("oauth_tokens", 2).await;
    app.assert_database_count("oauth_codes", 0).await;

    let live = oauth::issue_tokens(client.id, user.id).await?;
    app.travel(2.days());
    oauth::prune_expired().await?;

    app.assert_database_count("oauth_tokens", 1).await;
    refresh(&app, &client, &secret, &live.refresh_token).await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn a_client_can_revoke_its_token(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let (client, secret, access, refresh_token) = sign_in(&app, &user).await?;

    app.post("/api/oauth/revoke")
        .form([
            ("client_id", client.client_id.as_str()),
            ("client_secret", secret.as_str()),
            ("token", refresh_token.as_str()),
        ])
        .await
        .assert_ok();

    app.get("/api/oauth/userinfo")
        .token(&access)
        .await
        .assert_unauthorized();

    Ok(())
}

#[laravel::test]
async fn logging_out_of_esas_ends_access_for_applications(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let (_, _, access, _) = sign_in(&app, &user).await?;

    app.post("/logout").acting_as(&user).await.assert_redirect();

    app.get("/api/oauth/userinfo")
        .token(&access)
        .await
        .assert_unauthorized();

    Ok(())
}

#[laravel::test]
async fn changing_the_password_ends_access_for_applications(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let (_, _, access, _) = sign_in(&app, &user).await?;

    app.put("/account/password")
        .acting_as(&user)
        .form([
            ("current_password", "password"),
            ("password", "password-baru-123"),
            ("password_confirmation", "password-baru-123"),
        ])
        .await
        .assert_redirect();

    app.get("/api/oauth/userinfo")
        .token(&access)
        .await
        .assert_unauthorized();

    Ok(())
}

#[laravel::test]
async fn an_application_can_ask_to_sign_the_user_out(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let (client, _, access, _) = sign_in(&app, &user).await?;

    app.get(format!(
        "/oauth/logout?client_id={}&post_logout_redirect_uri={SIGNED_OUT}",
        client.client_id
    ))
    .acting_as(&user)
    .await
    .assert_inertia()
    .component("oauth/Logout");

    app.post("/oauth/logout")
        .acting_as(&user)
        .form([
            ("client_id", client.client_id.as_str()),
            ("post_logout_redirect_uri", SIGNED_OUT),
        ])
        .await
        .assert_redirect_to(SIGNED_OUT)
        .assert_guest();

    app.get("/api/oauth/userinfo")
        .token(&access)
        .await
        .assert_unauthorized();

    Ok(())
}

#[laravel::test]
async fn sign_out_never_redirects_to_an_unregistered_address(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let (client, _) = client().await?;

    app.post("/oauth/logout")
        .acting_as(&user)
        .form([
            ("client_id", client.client_id.as_str()),
            ("post_logout_redirect_uri", "http://evil.example/"),
        ])
        .await
        .assert_redirect_to("/login");

    Ok(())
}

const APP_CALLBACK: &str = "com.example.essmobile://callback";

#[laravel::test]
async fn a_mobile_app_signs_in_through_its_own_scheme_without_a_secret(app: Application) -> laravel::Result<()> {
    let (client, secret) = oauth::register_client(
        "ESS Mobile",
        &[APP_CALLBACK.to_owned()],
        Some("com.example.essmobile://signed-out"),
        false,
    )
    .await?;
    assert!(secret.is_none());
    let user = User::factory().create().await?;

    let url = authorize_url(&client).replace(CALLBACK, APP_CALLBACK);
    let response = app.get(url).acting_as(&user).await;
    let location = response.header("location").expect("a redirect to the app").to_owned();
    assert!(location.starts_with(&format!("{APP_CALLBACK}?code=")), "{location}");
    let code = location
        .split_once("code=")
        .and_then(|(_, rest)| rest.split('&').next())
        .expect("a code");

    app.post("/api/oauth/token")
        .form([
            ("grant_type", "authorization_code"),
            ("client_id", client.client_id.as_str()),
            ("redirect_uri", APP_CALLBACK),
            ("code", code),
            ("code_verifier", VERIFIER),
        ])
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test]
async fn only_an_app_without_a_secret_may_return_to_a_scheme_of_its_own(app: Application) -> laravel::Result<()> {
    let server = oauth::register_client("Web", &[APP_CALLBACK.to_owned()], None, true).await;
    assert!(server.is_err());

    // A scheme without a domain in it could be anyone's.
    for uri in [
        "essmobile://callback",
        "javascript:alert(1)",
        "com.example.essmobile://callback#bagian",
        "http://jahat.example/callback",
    ] {
        let refused = oauth::register_client("Jahat", &[uri.to_owned()], None, false).await;
        assert!(refused.is_err(), "{uri}");
    }
    app.assert_database_count("oauth_clients", 0).await;

    // ESAS itself calls the notice addresses, so those stay on the web.
    let (client, _) = oauth::register_client("ESS Mobile", &[APP_CALLBACK.to_owned()], None, false).await?;
    assert!(
        oauth::set_notification_uris(client, Some(APP_CALLBACK), None)
            .await
            .is_err()
    );

    Ok(())
}
