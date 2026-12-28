use app::mail::{AccountExists, PasswordResetLink, VerificationLink};
use app::models::{SocialAccount, User};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use laravel::auth::social::{self, Provider};
use laravel::http::client;
use laravel::mail;
use laravel::testing::prelude::*;
use ring::rand::SystemRandom;
use ring::signature::{
    ECDSA_P256_SHA256_FIXED, ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair, UnparsedPublicKey,
};
use serde_json::Value;

fn configured() -> Application {
    app::testing::configure()
        .with_env("APPLE_CLIENT_ID", "com.example.esas")
        .with_env("APPLE_TEAM_ID", "TEAM123456")
        .with_env("APPLE_KEY_ID", "KEY1234567")
        .with_env("APPLE_PRIVATE_KEY_PATH", apple_key().0)
        .with_env("INSTAGRAM_CLIENT_ID", "ig-id")
        .with_env("INSTAGRAM_CLIENT_SECRET", "ig-secret")
        .with_env("TIKTOK_CLIENT_ID", "tt-key")
        .with_env("TIKTOK_CLIENT_SECRET", "tt-secret")
        .create()
}

/// A throwaway signing key in the `.p8` form Apple hands out, with its public key.
fn apple_key() -> (String, Vec<u8>) {
    static KEY: std::sync::OnceLock<(String, Vec<u8>)> = std::sync::OnceLock::new();

    KEY.get_or_init(|| {
        let random = SystemRandom::new();
        let document = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &random).unwrap();
        let pair = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, document.as_ref(), &random).unwrap();
        let encoded = base64::engine::general_purpose::STANDARD.encode(document.as_ref());
        let path = std::env::temp_dir().join(format!("esas-apple-{}.p8", std::process::id()));
        std::fs::write(
            &path,
            format!("-----BEGIN PRIVATE KEY-----\n{encoded}\n-----END PRIVATE KEY-----\n"),
        )
        .unwrap();

        (path.display().to_string(), pair.public_key().as_ref().to_vec())
    })
    .clone()
}

fn google(id: &str, email: &str) -> social::SocialFake {
    social::fake().with(
        Provider::GOOGLE,
        social::User::fake(id).name("Sari Wijaya").verified_email(email),
    )
}

async fn linked(provider: &str, id: &str) -> laravel::Result<Option<SocialAccount>> {
    SocialAccount::first_where(SocialAccount::provider.eq(provider) & SocialAccount::provider_user_id.eq(id)).await
}

#[laravel::test]
async fn the_login_and_register_pages_offer_the_five_providers(app: Application) {
    for page in ["/login", "/register"] {
        app.get(page)
            .await
            .assert_inertia()
            .equals("providers.0.key", "google")
            .equals("providers.1.key", "apple")
            .equals("providers.2.key", "facebook")
            .equals("providers.3.key", "instagram")
            .equals("providers.4.key", "tiktok");
    }
}

#[laravel::test]
async fn a_new_visitor_signs_up_with_google_without_a_password(app: Application) -> laravel::Result<()> {
    let _social = google("g-1", "Sari@Example.com");

    app.get("/auth/google/callback").await.assert_redirect_to("/tenants");

    let user = User::first_where(User::email.eq("sari@example.com")).await?.unwrap();
    assert!(user.email_verified_at.is_some());
    assert!(user.password.is_none());
    assert_eq!(linked("google", "g-1").await?.unwrap().user_id, user.id);

    Ok(())
}

#[laravel::test]
async fn a_returning_visitor_is_found_by_provider_id_not_email(app: Application) -> laravel::Result<()> {
    let first = google("g-1", "sari@example.com");
    app.get("/auth/google/callback").await.assert_redirect_to("/tenants");
    drop(first);

    let _social = google("g-1", "sari.baru@example.com");
    app.get("/auth/google/callback").await.assert_redirect_to("/tenants");

    assert_eq!(User::query().count().await?, 1);

    Ok(())
}

#[laravel::test]
async fn a_verified_address_links_to_the_existing_account(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let _social = google("g-1", &user.email);

    app.get("/auth/google/callback").await.assert_redirect_to("/tenants");

    assert_eq!(linked("google", "g-1").await?.unwrap().user_id, user.id);
    assert!(User::find_or_fail(user.id).await?.password.is_some());

    Ok(())
}

#[laravel::test]
async fn claiming_an_unverified_account_removes_whatever_was_set_on_it(app: Application) -> laravel::Result<()> {
    let squatter = User::factory().unverified().create().await?;
    laravel::model::create!(SocialAccount {
        user_id: squatter.id,
        provider: "tiktok",
        provider_user_id: "attacker",
    })
    .await?;
    let _social = google("g-1", &squatter.email);

    app.get("/auth/google/callback").await.assert_redirect_to("/tenants");

    let user = User::find_or_fail(squatter.id).await?;
    assert!(user.password.is_none());
    assert!(user.email_verified_at.is_some());
    assert!(linked("tiktok", "attacker").await?.is_none());

    Ok(())
}

#[laravel::test]
async fn suspended_accounts_cannot_come_in_through_a_provider(app: Application) -> laravel::Result<()> {
    let user = User::factory().suspended().create().await?;
    let _social = google("g-1", &user.email);

    app.get("/auth/google/callback").await.assert_redirect_to("/login");

    app.get("/account").await.assert_redirect_to("/login");

    Ok(())
}

#[laravel::test]
async fn cancelling_at_the_provider_returns_to_login(app: Application) {
    let _social = social::fake().denied(Provider::GOOGLE);

    app.get("/auth/google/callback").await.assert_redirect_to("/login");
}

#[laravel::test]
async fn signing_in_returns_to_the_page_that_asked_for_it(app: Application) {
    let _social = google("g-1", "sari@example.com");
    let asked = app.get("/account").await;

    app.get("/auth/google/callback")
        .with_cookies_from(&asked)
        .await
        .assert_redirect_to("/account");
}

#[laravel::test]
async fn facebook_addresses_are_confirmed_by_email_before_they_count(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let _social = social::fake().with(
        "facebook",
        social::User::fake("fb-1")
            .name("Budi")
            .unverified_email("budi@example.com"),
    );

    let callback = app.get("/auth/facebook/callback").await;
    callback.assert_redirect_to("/auth/complete");

    app.get("/auth/complete")
        .with_cookies_from(&callback)
        .await
        .assert_inertia()
        .component("auth/CompleteRegistration")
        .equals("email", "budi@example.com")
        .equals("name", "Budi");

    app.post("/auth/complete")
        .with_cookies_from(&callback)
        .form([("name", "Budi"), ("email", "budi@example.com")])
        .await
        .assert_redirect_to("/login")
        .assert_guest();

    let user = User::first_where(User::email.eq("budi@example.com")).await?.unwrap();
    assert!(user.email_verified_at.is_none());
    assert_eq!(linked("facebook", "fb-1").await?.unwrap().user_id, user.id);
    mail.assert_queued_where::<VerificationLink>(|email| email.has_to("budi@example.com"));

    Ok(())
}

#[laravel::test]
async fn an_address_already_registered_cannot_be_taken_by_an_unverified_provider(
    app: Application,
) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory().create().await?;

    app.post("/auth/complete")
        .with_session(json!({ "social_pending": { "network": "tiktok", "id": "tt-9", "name": "X", "email": null } }))
        .form([("name", "X"), ("email", user.email.as_str())])
        .await
        .assert_redirect_to("/login")
        .assert_guest();

    assert!(linked("tiktok", "tt-9").await?.is_none());
    mail.assert_queued_where::<AccountExists>(|email| email.has_to(&user.email));

    Ok(())
}

#[laravel::test]
async fn completing_registration_needs_a_pending_login(app: Application) {
    app.get("/auth/complete").await.assert_redirect_to("/login");
    app.post("/auth/complete")
        .form([("name", "X"), ("email", "x@example.com")])
        .await
        .assert_redirect_to("/login");
}

#[laravel::test]
async fn a_signed_in_user_links_and_unlinks_a_provider(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let _social = google("g-1", "alamat-lain@example.com");

    app.get("/auth/google/callback")
        .acting_as(&user)
        .await
        .assert_redirect_to("/account");
    assert_eq!(linked("google", "g-1").await?.unwrap().user_id, user.id);

    app.delete("/account/social/google")
        .acting_as(&user)
        .await
        .assert_redirect();
    assert!(linked("google", "g-1").await?.is_none());

    Ok(())
}

#[laravel::test]
async fn a_provider_account_belongs_to_one_user(app: Application) -> laravel::Result<()> {
    let _social = google("g-1", "sari@example.com");
    app.get("/auth/google/callback").await.assert_redirect_to("/tenants");
    let other = User::factory().create().await?;

    app.get("/auth/google/callback")
        .acting_as(&other)
        .await
        .assert_invalid(&["social"]);

    assert_ne!(linked("google", "g-1").await?.unwrap().user_id, other.id);

    Ok(())
}

#[laravel::test]
async fn the_only_way_in_cannot_be_unlinked(app: Application) -> laravel::Result<()> {
    let _social = google("g-1", "sari@example.com");
    app.get("/auth/google/callback").await.assert_redirect_to("/tenants");
    let user = User::first_where(User::email.eq("sari@example.com")).await?.unwrap();

    app.delete("/account/social/google")
        .acting_as(&user)
        .await
        .assert_invalid(&["social"]);

    assert!(linked("google", "g-1").await?.is_some());
    app.get("/account")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("hasPassword", false);

    Ok(())
}

#[laravel::test]
async fn resetting_the_password_of_an_unverified_account_drops_its_links(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory().unverified().create().await?;
    laravel::model::create!(SocialAccount {
        user_id: user.id,
        provider: "tiktok",
        provider_user_id: "attacker",
    })
    .await?;

    app.post("/forgot-password")
        .form([("email", user.email.as_str())])
        .await
        .assert_redirect();
    let url = mail.queued::<PasswordResetLink>()[0].mailable().url.clone();
    let token = url
        .split("/reset-password/")
        .nth(1)
        .unwrap()
        .split('?')
        .next()
        .unwrap()
        .to_owned();

    app.post("/reset-password")
        .form([
            ("token", token.as_str()),
            ("email", user.email.as_str()),
            ("password", "rahasia-baru-123"),
            ("password_confirmation", "rahasia-baru-123"),
        ])
        .await
        .assert_redirect_to("/login");

    assert!(linked("tiktok", "attacker").await?.is_none());
    assert!(User::find_or_fail(user.id).await?.email_verified_at.is_some());

    Ok(())
}

#[laravel::test]
async fn a_provider_without_credentials_explains_how_to_set_it_up(app: Application) {
    app.get("/auth/google/redirect")
        .await
        .assert_inertia()
        .component("auth/SocialSetup")
        .equals("setup.label", "Google")
        .equals("setup.variables.0", "GOOGLE_CLIENT_ID")
        .equals("setup.variables.1", "GOOGLE_CLIENT_SECRET")
        .equals("setup.callbackUrl", laravel::url::to("/auth/google/callback"));

    app.get("/auth/apple/redirect")
        .await
        .assert_inertia()
        .has_count("setup.variables", 4)
        .equals("setup.callbackUrl", laravel::url::to("/api/auth/apple/callback"));

    app.get("/auth/myspace/redirect").await.assert_not_found();
}

/// Without `app::testing`, which refuses to touch a production database.
fn in_production() -> Application {
    app::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_ENV", "production"),
            ("TENANCY_SHARED_PASSWORD", app::testing::SHARED_PASSWORD),
            ("CACHE_STORE", "memory"),
            ("SESSION_DRIVER", "memory"),
            ("GOOGLE_CLIENT_ID", ""),
            ("APPLE_CLIENT_ID", ""),
            ("FACEBOOK_CLIENT_ID", ""),
            ("INSTAGRAM_CLIENT_ID", ""),
            ("TIKTOK_CLIENT_ID", ""),
        ])
        .create()
}

#[laravel::test(app = in_production)]
async fn production_neither_offers_nor_explains_unconfigured_providers(app: Application) {
    app.get("/login").await.assert_inertia().has_count("providers", 0);
    app.get("/auth/google/redirect").await.assert_not_found();
    app.get("/auth/tiktok/redirect").await.assert_not_found();
}

#[laravel::test(app = configured)]
async fn tiktok_sends_its_client_key_and_returns_without_an_email(app: Application) -> laravel::Result<()> {
    let location = app.get("/auth/tiktok/redirect").await;
    location.assert_redirect();
    let url = location.header("location").unwrap().to_owned();
    assert!(url.starts_with("https://www.tiktok.com/v2/auth/authorize/?"));
    assert!(url.contains("client_key=tt-key"));
    assert!(url.contains("scope=user.info.basic"));

    let http = client::fake()
        .with(
            "open.tiktokapis.com/v2/oauth/token/",
            json!({ "access_token": "at", "open_id": "tt-1" }),
        )
        .with(
            "open.tiktokapis.com/v2/user/info/*",
            json!({ "data": { "user": { "open_id": "tt-1", "display_name": "Rani" } } }),
        );

    app.get("/auth/tiktok/callback?code=abc&state=s1")
        .with_session(json!({ "oauth_state": { "tiktok": "s1" } }))
        .await
        .assert_redirect_to("/auth/complete");

    http.assert_sent(|request| request.data()["client_key"] == "tt-key" && request.data()["code"] == "abc");

    Ok(())
}

#[laravel::test(app = configured)]
async fn a_callback_this_session_did_not_start_is_refused(app: Application) {
    let http = client::fake();

    app.get("/auth/tiktok/callback?code=abc&state=forged")
        .with_session(json!({ "oauth_state": { "tiktok": "s1" } }))
        .await
        .assert_redirect_to("/login");

    http.assert_sent_count(0);
}

#[laravel::test(app = configured)]
async fn instagram_reads_the_token_wrapped_in_data(app: Application) -> laravel::Result<()> {
    let _http = client::fake()
        .with(
            "api.instagram.com/oauth/access_token",
            json!({ "data": [{ "access_token": "at", "user_id": "17841", "permissions": "instagram_business_basic" }] }),
        )
        .with("graph.instagram.com/me*", json!({ "user_id": "17841", "username": "tokorani" }));

    let callback = app
        .get("/auth/instagram/callback?code=abc&state=s1")
        .with_session(json!({ "oauth_state": { "instagram": "s1" } }))
        .await;
    callback.assert_redirect_to("/auth/complete");

    app.get("/auth/complete")
        .with_cookies_from(&callback)
        .await
        .assert_inertia()
        .equals("name", "tokorani");

    Ok(())
}

#[laravel::test(app = configured)]
async fn apple_asks_for_a_posted_callback(app: Application) {
    let redirect = app.get("/auth/apple/redirect").await;
    let url = redirect.header("location").unwrap().to_owned();

    assert!(url.starts_with("https://appleid.apple.com/auth/authorize?"));
    assert!(url.contains("response_mode=form_post"));
    assert!(url.contains("%2Fapi%2Fauth%2Fapple%2Fcallback"));
}

#[laravel::test(app = configured)]
async fn apples_posted_callback_is_handed_on_as_a_get_without_touching_the_session(app: Application) {
    let response = app
        .post("/api/auth/apple/callback")
        .form([
            ("code", "abc"),
            ("state", "s1"),
            ("user", r#"{"name":{"firstName":"Dewi","lastName":"Lestari"}}"#),
        ])
        .await;

    response.assert_status(303);
    let location = response.header("location").unwrap();
    assert!(location.contains("/auth/apple/callback?code=abc&state=s1&name=Dewi+Lestari"));
    assert!(response.header("set-cookie").is_none());
}

#[laravel::test(app = configured)]
async fn apple_signs_up_with_a_signed_client_secret(app: Application) -> laravel::Result<()> {
    let claims = json!({
        "iss": "https://appleid.apple.com",
        "aud": "com.example.esas",
        "exp": laravel::now().timestamp().as_second() + 600,
        "sub": "apple-1",
        "email": "dewi@privaterelay.appleid.com",
        "email_verified": "true",
    });
    let id_token = format!("e30.{}.sig", URL_SAFE_NO_PAD.encode(claims.to_string()));
    let http = client::fake().with(
        "appleid.apple.com/auth/token",
        json!({ "access_token": "at", "id_token": id_token }),
    );

    app.get("/auth/apple/callback?code=abc&state=s1&name=Dewi+Lestari")
        .with_session(json!({ "oauth_state": { "apple": "s1" } }))
        .await
        .assert_redirect_to("/tenants");

    let user = User::first_where(User::email.eq("dewi@privaterelay.appleid.com"))
        .await?
        .unwrap();
    assert_eq!(user.name, "Dewi Lestari");
    assert!(user.email_verified_at.is_some());
    http.assert_sent(|request| signed_by_apple_key(&request.data()["client_secret"]));

    Ok(())
}

fn signed_by_apple_key(secret: &Value) -> bool {
    let mut parts = secret.as_str().unwrap_or_default().rsplitn(2, '.');
    let (Some(signature), Some(message)) = (parts.next(), parts.next()) else {
        return false;
    };
    let Ok(signature) = URL_SAFE_NO_PAD.decode(signature) else {
        return false;
    };

    UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, apple_key().1)
        .verify(message.as_bytes(), &signature)
        .is_ok()
}

#[laravel::test(app = configured)]
async fn an_apple_token_for_another_application_is_refused(app: Application) -> laravel::Result<()> {
    let claims = json!({
        "iss": "https://appleid.apple.com",
        "aud": "com.example.other",
        "exp": laravel::now().timestamp().as_second() + 600,
        "sub": "apple-1",
        "email": "dewi@example.com",
        "email_verified": true,
    });
    let id_token = format!("e30.{}.sig", URL_SAFE_NO_PAD.encode(claims.to_string()));
    let _http = client::fake().with("appleid.apple.com/auth/token", json!({ "id_token": id_token }));

    app.get("/auth/apple/callback?code=abc&state=s1")
        .with_session(json!({ "oauth_state": { "apple": "s1" } }))
        .await
        .assert_redirect_to("/login");

    assert_eq!(User::query().count().await?, 0);

    Ok(())
}
