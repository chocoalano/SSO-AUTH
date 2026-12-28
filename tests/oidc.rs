use app::actions::{oauth, oidc};
use app::models::{OauthClient, User};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use ring::signature::{RSA_PKCS1_2048_8192_SHA256, RsaPublicKeyComponents};
use serde_json::Value;

const VERIFIER: &str = "verifier-yang-cukup-panjang-untuk-pkce-1234567890";
const CHALLENGE: &str = "LzjCfu77wucHwNSyuMH7FPT8JHOaJjbqhPDwuGTIZ0s";
const CALLBACK: &str = "http://localhost:4001/callback";
const SIGNED_OUT: &str = "http://localhost:4001/";

async fn client() -> laravel::Result<(OauthClient, String)> {
    let (client, secret) = oauth::register_client("HRMS", &[CALLBACK.to_owned()], Some(SIGNED_OUT), true).await?;

    Ok((client, secret.expect("a confidential client has a secret")))
}

async fn person() -> laravel::Result<User> {
    let user = User::factory().create().await?;

    User::find_or_fail(user.id).await
}

fn authorize_url(client: &OauthClient, extra: &str) -> String {
    format!(
        "/oauth/authorize?response_type=code&client_id={}&redirect_uri={CALLBACK}&state=st&code_challenge={CHALLENGE}&code_challenge_method=S256{extra}",
        client.client_id
    )
}

fn parameter(response: &TestResponse, name: &str) -> Option<String> {
    let location = response.header("location")?;

    url::Url::parse(location)
        .ok()?
        .query_pairs()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.into_owned())
}

async fn exchange(app: &Application, client: &OauthClient, secret: &str, code: &str) -> Value {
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
        .assert_ok()
        .json()
}

/// Signs the user in with the given extra parameters and returns the token response.
async fn tokens(app: &Application, user: &User, extra: &str) -> laravel::Result<(OauthClient, String, Value)> {
    let (client, secret) = client().await?;
    let response = app.get(authorize_url(&client, extra)).acting_as(user).await;
    let code = parameter(&response, "code").expect("a code");
    let tokens = exchange(app, &client, &secret, &code).await;

    Ok((client, secret, tokens))
}

fn decoded(part: &str) -> Value {
    serde_json::from_slice(&URL_SAFE_NO_PAD.decode(part).expect("base64url")).expect("JSON")
}

/// Checks the signature the way a client would, with only the published keys.
async fn verified_claims(app: &Application, token: &str) -> Value {
    let keys: Value = app.get("/.well-known/jwks.json").await.assert_ok().json();
    let mut parts = token.split('.');
    let (header, claims, signature) = (
        parts.next().expect("a header"),
        parts.next().expect("claims"),
        parts.next().expect("a signature"),
    );
    let key = keys["keys"]
        .as_array()
        .expect("a key list")
        .iter()
        .find(|key| key["kid"] == decoded(header)["kid"])
        .expect("the signing key is published");
    let part = |name: &str| URL_SAFE_NO_PAD.decode(key[name].as_str().expect(name)).expect(name);

    RsaPublicKeyComponents {
        n: part("n"),
        e: part("e"),
    }
    .verify(
        &RSA_PKCS1_2048_8192_SHA256,
        format!("{header}.{claims}").as_bytes(),
        &URL_SAFE_NO_PAD.decode(signature).expect("base64url"),
    )
    .expect("the signature matches");

    decoded(claims)
}

fn issuer() -> String {
    laravel::config().app.url.clone()
}

#[laravel::test]
async fn discovery_points_clients_to_every_endpoint(app: Application) {
    let document: Value = app.get("/.well-known/openid-configuration").await.assert_ok().json();

    let issuer = issuer();
    assert_eq!(document["issuer"], issuer);
    assert_eq!(document["authorization_endpoint"], format!("{issuer}/oauth/authorize"));
    assert_eq!(document["token_endpoint"], format!("{issuer}/api/oauth/token"));
    assert_eq!(document["userinfo_endpoint"], format!("{issuer}/api/oauth/userinfo"));
    assert_eq!(document["jwks_uri"], format!("{issuer}/.well-known/jwks.json"));
    assert_eq!(document["end_session_endpoint"], format!("{issuer}/oauth/logout"));
    assert_eq!(document["id_token_signing_alg_values_supported"], json!(["RS256"]));
    assert_eq!(document["code_challenge_methods_supported"], json!(["S256"]));
}

#[laravel::test]
async fn an_openid_sign_in_returns_a_signed_id_token(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let user = person().await?;
    let (client, _, tokens) = tokens(&app, &user, "&scope=openid%20profile%20email&nonce=n-123").await?;

    let claims = verified_claims(&app, tokens["id_token"].as_str().expect("an ID token")).await;

    assert_eq!(claims["iss"], issuer());
    assert_eq!(claims["sub"], user.public_id.to_string());
    assert_eq!(claims["aud"], client.client_id);
    assert_eq!(claims["nonce"], "n-123");
    assert_eq!(claims["name"], user.name);
    assert_eq!(claims["email"], user.email);
    assert_eq!(claims["email_verified"], true);
    assert_eq!(claims["exp"].as_i64().unwrap() - claims["iat"].as_i64().unwrap(), 900);
    assert_eq!(tokens["scope"], "openid profile email");

    Ok(())
}

#[laravel::test]
async fn without_the_openid_scope_there_is_no_id_token(app: Application) -> laravel::Result<()> {
    let user = person().await?;
    let (_, _, tokens) = tokens(&app, &user, "").await?;

    assert!(tokens.get("id_token").is_none());

    Ok(())
}

#[laravel::test]
async fn an_application_only_learns_what_it_asked_for(app: Application) -> laravel::Result<()> {
    let user = person().await?;
    let (client, _, tokens) = tokens(&app, &user, "&scope=openid").await?;

    let claims = verified_claims(&app, tokens["id_token"].as_str().expect("an ID token")).await;
    assert!(claims.get("email").is_none());
    assert!(claims.get("name").is_none());

    let userinfo: Value = app
        .post("/api/oauth/userinfo")
        .token(tokens["access_token"].as_str().expect("an access token"))
        .await
        .assert_ok()
        .json();
    assert_eq!(
        userinfo,
        json!({ "sub": user.public_id.to_string(), "aud": client.client_id })
    );

    Ok(())
}

#[laravel::test]
async fn refreshing_renews_the_id_token_without_the_nonce(app: Application) -> laravel::Result<()> {
    let user = person().await?;
    let (client, secret, first) = tokens(&app, &user, "&scope=openid&nonce=once").await?;

    let second: Value = app
        .post("/api/oauth/token")
        .form([
            ("grant_type", "refresh_token"),
            ("client_id", client.client_id.as_str()),
            ("client_secret", secret.as_str()),
            (
                "refresh_token",
                first["refresh_token"].as_str().expect("a refresh token"),
            ),
        ])
        .await
        .assert_ok()
        .json();

    let claims = verified_claims(&app, second["id_token"].as_str().expect("an ID token")).await;
    assert_eq!(claims["sub"], user.public_id.to_string());
    assert!(claims.get("nonce").is_none());

    Ok(())
}

#[laravel::test]
async fn state_is_required_and_the_issuer_comes_back_with_the_answer(app: Application) -> laravel::Result<()> {
    let user = person().await?;
    let (client, _) = client().await?;

    let response = app
        .get(authorize_url(&client, "").replace("&state=st", ""))
        .acting_as(&user)
        .await;
    assert_eq!(parameter(&response, "error").as_deref(), Some("invalid_request"));
    app.assert_database_count("oauth_codes", 0).await;

    let response = app.get(authorize_url(&client, "")).acting_as(&user).await;
    assert_eq!(parameter(&response, "iss"), Some(issuer()));

    Ok(())
}

#[laravel::test]
async fn a_silent_check_never_shows_a_page(app: Application) -> laravel::Result<()> {
    let (client, _) = client().await?;

    let response = app.get(authorize_url(&client, "&prompt=none")).await;
    assert_eq!(parameter(&response, "error").as_deref(), Some("login_required"));
    assert_eq!(parameter(&response, "state").as_deref(), Some("st"));

    let unverified = User::factory().unverified().create().await?;
    let response = app
        .get(authorize_url(&client, "&prompt=none"))
        .acting_as(&unverified)
        .await;
    assert_eq!(parameter(&response, "error").as_deref(), Some("interaction_required"));

    let user = person().await?;
    let response = app.get(authorize_url(&client, "&prompt=none")).acting_as(&user).await;
    assert!(parameter(&response, "code").is_some());

    Ok(())
}

async fn log_in(app: &Application, user: &User) -> TestResponse {
    let response = app
        .post("/login")
        .form([("email", user.email.as_str()), ("password", "password")])
        .await;
    response.assert_redirect();

    response
}

#[laravel::test]
async fn an_application_can_ask_for_a_fresh_sign_in(app: Application) -> laravel::Result<()> {
    let user = person().await?;
    let (client, _) = client().await?;

    let page = app.get(authorize_url(&client, "&prompt=login")).acting_as(&user).await;
    page.assert_inertia()
        .component("oauth/Reauthenticate")
        .equals("application", "HRMS");
    app.assert_database_count("oauth_codes", 0).await;

    // The address to come back to no longer asks again, or it would go round for ever.
    let continue_to = authorize_url(&client, "");
    let left = app
        .post("/oauth/reauthentication")
        .acting_as(&user)
        .form([("continue_to", authorize_url(&client, "&prompt=login&max_age=0"))])
        .await;
    left.assert_redirect_to("/login").assert_guest();

    let back = app
        .post("/login")
        .with_cookies_from(&left)
        .form([("email", user.email.as_str()), ("password", "password")])
        .await;
    assert!(
        back.header("location").unwrap().ends_with(&continue_to),
        "{:?}",
        back.header("location")
    );

    Ok(())
}

#[laravel::test]
async fn re_authentication_only_returns_to_the_authorization_page(app: Application) -> laravel::Result<()> {
    let user = person().await?;
    let left = app
        .post("/oauth/reauthentication")
        .acting_as(&user)
        .form([("continue_to", "https://evil.example/oauth/authorize?x=1")])
        .await;

    app.post("/login")
        .with_cookies_from(&left)
        .form([("email", user.email.as_str()), ("password", "password")])
        .await
        .assert_redirect_to("/tenants");

    Ok(())
}

#[laravel::test]
async fn max_age_is_measured_from_when_the_person_signed_in(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let user = person().await?;
    let (client, secret) = client().await?;
    let session = log_in(&app, &user).await;
    let signed_in_at = laravel::now().timestamp().as_second();

    app.travel(4.minutes());
    let response = app
        .get(authorize_url(&client, "&scope=openid&max_age=300"))
        .with_cookies_from(&session)
        .await;
    let code = parameter(&response, "code").expect("recent enough");
    let tokens = exchange(&app, &client, &secret, &code).await;
    let claims = verified_claims(&app, tokens["id_token"].as_str().unwrap()).await;
    assert_eq!(claims["auth_time"], signed_in_at);

    app.travel(2.minutes());
    app.get(authorize_url(&client, "&scope=openid&max_age=300"))
        .with_cookies_from(&session)
        .await
        .assert_inertia()
        .component("oauth/Reauthenticate");

    Ok(())
}

#[laravel::test]
async fn an_id_token_hint_names_the_application_signing_out(app: Application) -> laravel::Result<()> {
    let user = person().await?;
    let (client, _, tokens) = tokens(&app, &user, "&scope=openid").await?;
    let hint = tokens["id_token"].as_str().unwrap();
    let query = format!("id_token_hint={hint}&post_logout_redirect_uri={SIGNED_OUT}&state=bye");

    app.get(format!("/oauth/logout?{query}"))
        .acting_as(&user)
        .await
        .assert_inertia()
        .component("oauth/Logout")
        .equals("application", "HRMS")
        .equals("clientId", client.client_id.as_str());

    // A forged hint names nobody.
    let forged = format!("{}x", &hint[..hint.len() - 1]);
    app.get(format!("/oauth/logout?id_token_hint={forged}"))
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("application", Value::Null);

    let response = app
        .post("/oauth/logout")
        .acting_as(&user)
        .form([
            ("client_id", client.client_id.as_str()),
            ("post_logout_redirect_uri", SIGNED_OUT),
            ("state", "bye"),
        ])
        .await;
    assert_eq!(
        response.header("location"),
        Some(format!("{SIGNED_OUT}?state=bye").as_str())
    );

    Ok(())
}

#[laravel::test]
async fn rotating_the_signing_key_keeps_issued_tokens_checkable(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let user = person().await?;
    let (_, _, before) = tokens(&app, &user, "&scope=openid").await?;
    let before = before["id_token"].as_str().unwrap().to_owned();

    app.travel(1.seconds());
    oidc::rotate_key(false).await?;
    let (_, _, after) = tokens(&app, &user, "&scope=openid").await?;
    let after = after["id_token"].as_str().unwrap().to_owned();

    let kid = |token: &str| decoded(token.split('.').next().unwrap())["kid"].clone();
    assert_ne!(kid(&before), kid(&after));
    verified_claims(&app, &before).await;
    verified_claims(&app, &after).await;

    // The old key leaves once nothing signed with it can still be valid...
    app.travel(25.hours());
    oidc::prune_keys().await?;
    app.assert_database_count("signing_keys", 1).await;

    // ...and at once when it has leaked.
    app.travel(1.seconds());
    oidc::rotate_key(true).await?;
    app.assert_database_count("signing_keys", 1).await;

    Ok(())
}
