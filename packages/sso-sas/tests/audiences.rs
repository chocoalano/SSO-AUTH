mod common;

use common::{User, configure_with, platform, sign_in, sign_in_through};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use sso_sas::Audience;
use sso_sas::testing::FakePlatform;

const LOGOUT: &str = "http://schemas.openid.net/event/backchannel-logout";
const SUSPENDED: &str = "urn:sas:event:account-suspended";
const ACCESS_CHANGED: &str = "urn:sas:event:access-changed";

/// An application that lets candidates in as well, as E-REKRUT does.
fn create() -> Application {
    configure_with(
        FakePlatform::new().env(),
        sso_sas::service_provider::<User>().with_candidates(),
    )
    .create()
}

/// One that lets candidates in, but whose candidates' client is not set up.
fn create_without_a_candidate_client() -> Application {
    let [url, id, secret, ..] = FakePlatform::new().env();

    configure_with([url, id, secret], sso_sas::service_provider::<User>().with_candidates()).create()
}

/// One that never asked for candidates, as HRMS: given every setting all the same.
fn create_for_companies_only() -> Application {
    configure_with(FakePlatform::new().env(), sso_sas::service_provider::<User>()).create()
}

const CANDIDATE_DOOR: [(&str, &str); 6] = [
    ("GET", "/auth/sso-candidate/redirect"),
    ("GET", "/auth/sso-candidate/callback?code=code-1&state=any"),
    ("GET", "/auth/sso-candidate/home"),
    ("POST", "/auth/sso-candidate/logout"),
    ("POST", "/api/sso-candidate/backchannel-logout"),
    ("POST", "/api/sso-candidate/events"),
];

async fn knock(app: &Application, method: &str, path: &str) -> TestResponse {
    match method {
        "GET" => app.get(path).await,
        _ => app.post(path).await,
    }
}

async fn sign_in_as_candidate(app: &Application, platform: &FakePlatform, sub: &str) -> TestResponse {
    sign_in_through(app, platform, "sso-candidate", sub, None).await
}

async fn push_logout(app: &Application, door: &str, token: &str) -> TestResponse {
    app.post(format!("/api/{door}/backchannel-logout"))
        .form([("logout_token", token)])
        .await
}

async fn push_event(app: &Application, door: &str, token: &str) -> TestResponse {
    app.post(format!("/api/{door}/events"))
        .header("content-type", "application/secevent+jwt")
        .body(token.to_owned())
        .await
}

/// A message the platform signs for the candidates' client.
fn to_candidates(platform: &FakePlatform, sub: &str, jti: &str, event: &str, details: Value) -> String {
    platform.sign(&json!({
        "iss": FakePlatform::URL,
        "aud": FakePlatform::CANDIDATE_CLIENT_ID,
        "sub": sub,
        "iat": laravel::now().timestamp().as_second(),
        "jti": jti,
        "events": { event: details },
    }))
}

fn audience_of(dashboard: &TestResponse) -> Audience {
    serde_json::from_value(dashboard.json()["audience"].clone()).expect("the dashboard shows the audience")
}

fn signed_in_at(dashboard: &TestResponse) -> i64 {
    dashboard.json()["signed_in_at"]
        .as_i64()
        .expect("the dashboard shows when the session signed in")
}

fn grant_of(response: &TestResponse) -> String {
    response
        .session("sso_sas")
        .and_then(|link| link["grant"].as_str())
        .expect("the session is linked to a grant")
        .to_owned()
}

async fn grant_is_kept(grant: &str) -> laravel::Result<bool> {
    Ok(laravel::cache::get::<Value>(&format!("sso_sas:grant:{grant}"))
        .await?
        .is_some())
}

#[laravel::test(app = create)]
async fn candidate_sign_in_gets_no_tenants_and_audience_candidate(app: Application) -> laravel::Result<()> {
    // Sari has a tenant, but the candidates' client is not told about it.
    let platform = platform();
    let _fake = platform.serve();

    let callback = sign_in_as_candidate(&app, &platform, "sub-sari").await;
    let user = User::first_where(User::sub.eq("sub-sari"))
        .await?
        .expect("the account was made");
    callback.assert_redirect().assert_authenticated_as(&user);

    let dashboard = app.get("/dashboard").with_cookies_from(&callback).await;
    dashboard.assert_ok().assert_json_path("sub", "sub-sari");
    assert_eq!(audience_of(&dashboard), Audience::Candidate);
    assert_eq!(dashboard.json()["tenants"], json!([]));

    Ok(())
}

#[laravel::test(app = create)]
async fn company_sign_in_has_audience_company_and_tenants(app: Application) {
    let platform = platform();
    let _fake = platform.serve();

    let callback = sign_in(&app, &platform, "sub-sari").await;

    let dashboard = app.get("/dashboard").with_cookies_from(&callback).await;
    dashboard.assert_ok().assert_json_path("tenants.0", "toko-sari");
    assert_eq!(audience_of(&dashboard), Audience::Company);
}

#[laravel::test(app = create)]
async fn a_new_sign_in_through_the_other_door_replaces_the_session(app: Application) -> laravel::Result<()> {
    let platform = platform();
    let _fake = platform.serve();

    let company = sign_in(&app, &platform, "sub-sari").await;
    let before = app.get("/dashboard").with_cookies_from(&company).await;
    let old_grant = grant_of(&company);
    assert!(grant_is_kept(&old_grant).await?);

    app.travel(5.seconds());
    let candidate = sign_in_through(&app, &platform, "sso-candidate", "sub-sari", Some(&company)).await;
    let after = app.get("/dashboard").with_cookies_from(&candidate).await;

    after.assert_ok();
    assert_eq!(audience_of(&after), Audience::Candidate);
    assert!(signed_in_at(&after) > signed_in_at(&before));
    assert_ne!(grant_of(&candidate), old_grant);
    assert!(
        !grant_is_kept(&old_grant).await?,
        "the old grant is gone from the cache"
    );

    Ok(())
}

#[laravel::test(app = create)]
async fn refresh_uses_the_credentials_of_the_audience_that_signed_in(app: Application) {
    let platform = platform();
    let _fake = platform.serve();

    let signed_in = sign_in_as_candidate(&app, &platform, "sub-sari").await;
    platform.expire_access_tokens();

    // The platform takes a refresh token only from the client it was issued to, so a renewal with
    // the companies' client would end the session.
    app.travel(61.seconds());
    let dashboard = app.get("/dashboard").with_cookies_from(&signed_in).await;
    dashboard.assert_ok();
    assert_eq!(audience_of(&dashboard), Audience::Candidate);
    assert_eq!(platform.refresh_calls(), 1);

    // The token handed to the application is renewed the same way.
    app.travel(870.seconds());
    app.get("/token")
        .with_cookies_from(&signed_in)
        .await
        .assert_ok()
        .assert_json_path("token", "access-4");
    assert_eq!(platform.refresh_calls(), 2);
}

#[laravel::test(app = create)]
async fn access_changed_with_no_tenants_ends_company_sessions_only(app: Application) {
    let platform = platform();
    let _fake = platform.serve();

    let company = sign_in(&app, &platform, "sub-sari").await;
    let candidate = sign_in_as_candidate(&app, &platform, "sub-sari").await;

    push_event(
        &app,
        "sso-sas",
        &platform.event_token("sub-sari", "access-changed", json!({ "tenants": [] })),
    )
    .await
    .assert_status(202);

    app.get("/dashboard")
        .with_cookies_from(&company)
        .await
        .assert_redirect_contains("/auth/sso-sas/redirect");
    app.get("/dashboard").with_cookies_from(&candidate).await.assert_ok();
}

#[laravel::test(app = create)]
async fn suspend_and_backchannel_logout_end_both_audiences(app: Application) {
    let platform = platform();
    platform.person("sub-budi", "Budi Santoso", "budi@example.test");
    let _fake = platform.serve();

    // A suspension, sent to the companies' client.
    let sari_company = sign_in(&app, &platform, "sub-sari").await;
    let sari_candidate = sign_in_as_candidate(&app, &platform, "sub-sari").await;
    push_event(
        &app,
        "sso-sas",
        &platform.event_token("sub-sari", "account-suspended", json!({})),
    )
    .await
    .assert_status(202);

    // A sign-out, sent to the candidates' client.
    let budi_company = sign_in(&app, &platform, "sub-budi").await;
    let budi_candidate = sign_in_as_candidate(&app, &platform, "sub-budi").await;
    push_logout(
        &app,
        "sso-candidate",
        &to_candidates(&platform, "sub-budi", "jti-budi-out", LOGOUT, json!({})),
    )
    .await
    .assert_ok();

    for company in [&sari_company, &budi_company] {
        app.get("/dashboard")
            .with_cookies_from(company)
            .await
            .assert_redirect_contains("/auth/sso-sas/redirect");
    }
    for candidate in [&sari_candidate, &budi_candidate] {
        app.get("/dashboard")
            .with_cookies_from(candidate)
            .await
            .assert_redirect_contains("/auth/sso-candidate/redirect");
    }
}

#[laravel::test(app = create)]
async fn an_event_for_the_wrong_audience_is_refused(app: Application) -> laravel::Result<()> {
    let platform = platform();
    let _fake = platform.serve();

    let company = sign_in(&app, &platform, "sub-sari").await;
    let candidate = sign_in_as_candidate(&app, &platform, "sub-sari").await;

    let for_companies = platform.event_token("sub-sari", "account-suspended", json!({}));
    let response = push_event(&app, "sso-candidate", &for_companies).await;
    response.assert_status(400);
    assert_eq!(response.json()["err"], "invalid_request");

    let for_candidates = to_candidates(&platform, "sub-sari", "jti-wrong-door", SUSPENDED, json!({}));
    push_event(&app, "sso-sas", &for_candidates).await.assert_status(400);

    app.get("/dashboard").with_cookies_from(&company).await.assert_ok();
    app.get("/dashboard").with_cookies_from(&candidate).await.assert_ok();
    assert!(!User::first_where(User::sub.eq("sub-sari")).await?.unwrap().suspended);

    Ok(())
}

#[laravel::test(app = create)]
async fn signing_out_goes_through_the_client_the_session_signed_in_with(app: Application) {
    let platform = platform();
    let _fake = platform.serve();

    // Whichever door's logout it posts to.
    let signed_in = sign_in_as_candidate(&app, &platform, "sub-sari").await;
    let out = app.post("/auth/sso-sas/logout").with_cookies_from(&signed_in).await;
    let location = url::Url::parse(out.header("location").unwrap()).unwrap();
    let query: std::collections::HashMap<_, _> = location.query_pairs().into_owned().collect();

    out.assert_guest();
    assert_eq!(location.path(), "/oauth/logout");
    assert_eq!(query["client_id"], FakePlatform::CANDIDATE_CLIENT_ID);
}

#[laravel::test(app = create_for_companies_only)]
async fn without_candidates_the_package_adds_none_of_their_routes(app: Application) {
    let listed = app.command("route:list --json").await;
    listed.assert_successful();
    let routes: Vec<Value> = serde_json::from_str(listed.output()).expect("the route list");
    let uris: Vec<&str> = routes.iter().filter_map(|route| route["uri"].as_str()).collect();

    assert!(uris.contains(&"/auth/sso-sas/callback"), "{uris:?}");
    assert!(uris.iter().all(|uri| !uri.contains("sso-candidate")), "{uris:?}");
}

#[laravel::test(app = create_without_a_candidate_client)]
async fn a_candidate_door_without_its_client_stays_shut(app: Application) {
    let platform = platform();
    let _fake = platform.serve();

    for (method, path) in CANDIDATE_DOOR {
        knock(&app, method, path).await.assert_not_found();
    }

    let company = sign_in(&app, &platform, "sub-sari").await;
    app.get("/dashboard")
        .with_cookies_from(&company)
        .await
        .assert_ok()
        .assert_json_path("tenants.0", "toko-sari");
}

#[laravel::test(app = create)]
async fn a_candidate_session_never_carries_tenants(app: Application) {
    // The candidates' client tied to the catalogue by mistake, so the platform tells it of Sari's tenant.
    let platform = platform();
    platform.tie_candidate_client_to_the_catalogue();
    let _fake = platform.serve();

    let signed_in = sign_in_as_candidate(&app, &platform, "sub-sari").await;
    let dashboard = app.get("/dashboard").with_cookies_from(&signed_in).await;
    dashboard.assert_ok();
    assert_eq!(dashboard.json()["tenants"], json!([]));
    app.get("/tenants/toko-sari")
        .with_cookies_from(&signed_in)
        .await
        .assert_ok()
        .assert_json_path("member", false);

    // Nor after the next check asks the platform again.
    app.travel(61.seconds());
    let asked = platform.userinfo_calls();
    let dashboard = app.get("/dashboard").with_cookies_from(&signed_in).await;
    dashboard.assert_ok();
    assert_eq!(platform.userinfo_calls(), asked + 1);
    assert_eq!(dashboard.json()["tenants"], json!([]));
}

#[laravel::test(app = create)]
async fn access_changed_sent_to_the_candidates_client_ends_no_session(app: Application) {
    let platform = platform();
    let _fake = platform.serve();

    let company = sign_in(&app, &platform, "sub-sari").await;
    let candidate = sign_in_as_candidate(&app, &platform, "sub-sari").await;

    push_event(
        &app,
        "sso-candidate",
        &to_candidates(
            &platform,
            "sub-sari",
            "jti-access",
            ACCESS_CHANGED,
            json!({ "tenants": [] }),
        ),
    )
    .await
    .assert_status(202);

    app.get("/dashboard").with_cookies_from(&candidate).await.assert_ok();
    app.get("/dashboard").with_cookies_from(&company).await.assert_ok();
}

#[laravel::test(app = create)]
async fn a_change_of_company_access_leaves_candidate_sessions_alone(app: Application) {
    let platform = platform();
    let _fake = platform.serve();

    let company = sign_in(&app, &platform, "sub-sari").await;
    let candidate = sign_in_as_candidate(&app, &platform, "sub-sari").await;
    let asked = platform.userinfo_calls();

    push_event(
        &app,
        "sso-sas",
        &platform.event_token("sub-sari", "access-changed", json!({ "tenants": ["toko-sari"] })),
    )
    .await
    .assert_status(202);

    app.get("/dashboard").with_cookies_from(&candidate).await.assert_ok();
    assert_eq!(
        platform.userinfo_calls(),
        asked,
        "the candidate session is not asked about"
    );
    app.get("/dashboard").with_cookies_from(&company).await.assert_ok();
    assert_eq!(platform.userinfo_calls(), asked + 1, "the company session is");
}

#[laravel::test(app = create)]
async fn a_new_sign_in_through_the_same_door_leaves_the_old_grant_as_before(app: Application) -> laravel::Result<()> {
    let platform = platform();
    let _fake = platform.serve();

    let first = sign_in(&app, &platform, "sub-sari").await;
    let old_grant = grant_of(&first);

    app.travel(5.seconds());
    let again = sign_in_through(&app, &platform, "sso-sas", "sub-sari", Some(&first)).await;

    app.get("/dashboard").with_cookies_from(&again).await.assert_ok();
    assert_ne!(grant_of(&again), old_grant);
    assert!(grant_is_kept(&old_grant).await?, "the old grant is left to expire");

    Ok(())
}
