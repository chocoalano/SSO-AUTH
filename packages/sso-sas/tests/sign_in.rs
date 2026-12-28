mod common;

use common::{User, configure, create, platform, sign_in};
use laravel::testing::prelude::*;
use sso_sas::testing::FakePlatform;

#[laravel::test(app = create)]
async fn the_redirect_sends_people_to_the_platform_with_what_it_needs(app: Application) {
    let response = app.get("/auth/sso-sas/redirect").await;
    let location = url::Url::parse(response.header("location").unwrap()).unwrap();
    let query: std::collections::HashMap<_, _> = location.query_pairs().into_owned().collect();

    assert_eq!(location.origin().ascii_serialization(), FakePlatform::URL);
    assert_eq!(location.path(), "/oauth/authorize");
    assert_eq!(query["client_id"], FakePlatform::CLIENT_ID);
    assert_eq!(query["response_type"], "code");
    assert_eq!(query["code_challenge_method"], "S256");
    assert!(query["scope"].contains("openid"));
    assert!(query["redirect_uri"].ends_with("/auth/sso-sas/callback"));
    assert!(!query["state"].is_empty());
    assert!(!query["code_challenge"].is_empty());
}

#[laravel::test(app = create)]
async fn coming_back_from_the_platform_signs_the_person_in_and_keeps_their_tenants(
    app: Application,
) -> laravel::Result<()> {
    let platform = platform();
    let _fake = platform.serve();

    let callback = sign_in(&app, &platform, "sub-sari").await;
    callback.assert_redirect();

    let user = User::first_where(User::sub.eq("sub-sari"))
        .await?
        .expect("the account was made");
    assert_eq!(user.name, "Sari Wijaya");
    assert_eq!(user.email, "sari@example.test");
    callback.assert_authenticated_as(&user);

    app.get("/dashboard")
        .with_cookies_from(&callback)
        .await
        .assert_ok()
        .assert_json_path("sub", "sub-sari")
        .assert_json_path("tenants.0", "toko-sari");

    Ok(())
}

#[laravel::test(app = create)]
async fn a_second_sign_in_updates_the_account_instead_of_making_another(app: Application) -> laravel::Result<()> {
    let platform = platform();
    let _fake = platform.serve();

    sign_in(&app, &platform, "sub-sari").await;
    platform.rename("sub-sari", "Sari Kusuma");
    sign_in(&app, &platform, "sub-sari").await;

    assert_eq!(User::query().count().await?, 1);
    assert_eq!(
        User::first_where(User::sub.eq("sub-sari")).await?.unwrap().name,
        "Sari Kusuma"
    );

    Ok(())
}

#[laravel::test(app = create)]
async fn declining_at_the_platform_does_not_sign_anyone_in(app: Application) {
    let platform = platform();
    let _fake = platform.serve();

    let start = app.get("/auth/sso-sas/redirect").await;
    let callback = app
        .get("/auth/sso-sas/callback?error=access_denied")
        .with_cookies_from(&start)
        .await;

    callback
        .assert_redirect()
        .assert_guest()
        .assert_session_has("sso_sas.error", "access_denied");
}

#[laravel::test(app = create)]
async fn a_callback_with_the_wrong_state_is_refused(app: Application) {
    let platform = platform();
    let _fake = platform.serve();

    let start = app.get("/auth/sso-sas/redirect").await;
    let code = platform.authorize("sub-sari");
    let callback = app
        .get(format!("/auth/sso-sas/callback?code={code}&state=forged"))
        .with_cookies_from(&start)
        .await;

    callback.assert_guest();
    assert!(callback.status().as_u16() >= 400 || callback.header("location").is_some());
    assert!(
        !app.get("/dashboard")
            .with_cookies_from(&callback)
            .await
            .status()
            .is_success()
    );
}

#[laravel::test(app = create)]
async fn signing_out_ends_the_session_and_goes_through_the_platform(app: Application) {
    let platform = platform();
    let _fake = platform.serve();

    let signed_in = sign_in(&app, &platform, "sub-sari").await;
    let out = app.post("/auth/sso-sas/logout").with_cookies_from(&signed_in).await;
    let location = url::Url::parse(out.header("location").unwrap()).unwrap();

    assert_eq!(location.path(), "/oauth/logout");
    assert_eq!(location.origin().ascii_serialization(), FakePlatform::URL);
    out.assert_guest();

    // The old cookie no longer opens anything.
    app.get("/dashboard")
        .with_cookies_from(&signed_in)
        .await
        .assert_redirect_contains("/login");
}

#[laravel::test]
async fn a_platform_address_without_https_stops_the_application_booting() {
    let platform = platform();
    let error = configure(&platform)
        .with_env("SSO_SAS_URL", "http://sso.example.test")
        .create()
        .boot()
        .await
        .expect_err("booting should fail")
        .to_string();

    assert!(error.contains("https"), "{error}");
}

#[laravel::test]
async fn a_public_http_platform_needs_its_address_named() {
    let named = |address: &'static str| async move {
        let platform = platform();
        configure(&platform)
            .with_env("SSO_SAS_URL", "http://203.0.113.7:30005")
            .with_env("SSO_SAS_PLAIN_HTTP", address)
            .create()
            .boot()
            .await
            .map(drop)
            .map_err(|error| error.to_string())
    };

    assert!(
        named("http://203.0.113.8:30005")
            .await
            .is_err_and(|error| error.contains("https"))
    );
    assert_eq!(named("http://203.0.113.7:30005").await, Ok(()));
}
