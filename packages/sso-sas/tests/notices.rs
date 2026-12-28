mod common;

use common::{User, create, platform, sign_in};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

async fn push_logout(app: &Application, token: &str) -> TestResponse {
    app.post("/api/sso-sas/backchannel-logout")
        .form([("logout_token", token)])
        .await
}

async fn push_event(app: &Application, token: &str) -> TestResponse {
    app.post("/api/sso-sas/events")
        .header("content-type", "application/secevent+jwt")
        .body(token.to_owned())
        .await
}

fn claims(sub: &str, jti: &str) -> Value {
    json!({
        "iss": FakePlatform::URL,
        "aud": FakePlatform::CLIENT_ID,
        "sub": sub,
        "iat": laravel::now().timestamp().as_second(),
        "jti": jti,
        "events": { "http://schemas.openid.net/event/backchannel-logout": {} },
    })
}

#[laravel::test(app = create)]
async fn a_logout_from_the_platform_ends_every_session_of_that_person(app: Application) {
    let platform = platform();
    let _fake = platform.serve();

    let laptop = sign_in(&app, &platform, "sub-sari").await;
    let phone = sign_in(&app, &platform, "sub-sari").await;
    app.get("/dashboard").with_cookies_from(&laptop).await.assert_ok();

    push_logout(&app, &platform.logout_token("sub-sari")).await.assert_ok();

    for session in [&laptop, &phone] {
        app.get("/dashboard")
            .with_cookies_from(session)
            .await
            .assert_redirect_contains("/auth/sso-sas/redirect");
    }
}

#[laravel::test(app = create)]
async fn a_logout_for_one_person_leaves_the_others_signed_in(app: Application) {
    let platform = platform();
    platform.person("sub-budi", "Budi Santoso", "budi@example.test");
    let _fake = platform.serve();

    let sari = sign_in(&app, &platform, "sub-sari").await;
    let budi = sign_in(&app, &platform, "sub-budi").await;

    push_logout(&app, &platform.logout_token("sub-sari")).await.assert_ok();

    app.get("/dashboard").with_cookies_from(&sari).await.assert_redirect();
    app.get("/dashboard").with_cookies_from(&budi).await.assert_ok();
}

#[laravel::test(app = create)]
async fn a_logout_message_sent_again_does_not_sign_out_the_next_session(app: Application) {
    let platform = platform();
    let _fake = platform.serve();

    let token = platform.logout_token("sub-sari");
    sign_in(&app, &platform, "sub-sari").await;
    push_logout(&app, &token).await.assert_ok();

    app.travel(5.seconds());
    let again = sign_in(&app, &platform, "sub-sari").await;
    push_logout(&app, &token).await.assert_ok();

    app.get("/dashboard").with_cookies_from(&again).await.assert_ok();
}

#[laravel::test(app = create)]
async fn messages_that_the_platform_did_not_send_for_us_are_refused(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let signed_in = sign_in(&app, &platform, "sub-sari").await;

    let good = platform.logout_token("sub-sari");
    let tampered = {
        let mut parts: Vec<_> = good.split('.').map(str::to_owned).collect();
        parts[1] = parts[1].replacen(parts[1].chars().next().unwrap(), "Z", 1);
        parts.join(".")
    };
    let other_audience = platform.sign(&{
        let mut claims = claims("sub-sari", "jti-other-aud");
        claims["aud"] = json!("someone-else");
        claims
    });
    let other_issuer = platform.sign(&{
        let mut claims = claims("sub-sari", "jti-other-iss");
        claims["iss"] = json!("https://evil.example.test");
        claims
    });
    let long_ago = platform.sign(&{
        let mut claims = claims("sub-sari", "jti-old");
        claims["iat"] = json!(laravel::now().timestamp().as_second() - 3600);
        claims
    });
    let unsigned = platform.sign_with(
        &json!({ "alg": "none", "typ": "JWT", "kid": "test-key" }),
        &claims("sub-sari", "jti-none"),
    );
    let symmetric = platform.sign_with(
        &json!({ "alg": "HS256", "typ": "JWT", "kid": "test-key" }),
        &claims("sub-sari", "jti-hs"),
    );
    let no_events = platform.sign(&{
        let mut claims = claims("sub-sari", "jti-empty");
        claims.as_object_mut().unwrap().remove("events");
        claims
    });

    for (why, token) in [
        ("a signature that does not match", tampered),
        ("another application's audience", other_audience),
        ("another issuer", other_issuer),
        ("a message from an hour ago", long_ago),
        ("alg none", unsigned),
        ("a symmetric algorithm", symmetric),
        ("no events", no_events),
        ("not a token at all", "garbage".to_owned()),
    ] {
        let response = push_logout(&app, &token).await;
        assert_eq!(response.status().as_u16(), 400, "{why} should be refused");
        assert_eq!(response.json()["err"], "invalid_request", "{why}");
    }

    push_logout(&app, "").await.assert_status(400);
    app.get("/dashboard").with_cookies_from(&signed_in).await.assert_ok();
}

#[laravel::test(app = create)]
async fn a_suspension_closes_sessions_and_tells_the_application(app: Application) -> laravel::Result<()> {
    let platform = platform();
    let _fake = platform.serve();
    let signed_in = sign_in(&app, &platform, "sub-sari").await;

    push_event(&app, &platform.event_token("sub-sari", "account-suspended", json!({})))
        .await
        .assert_status(202);

    app.get("/dashboard")
        .with_cookies_from(&signed_in)
        .await
        .assert_redirect();
    assert!(User::first_where(User::sub.eq("sub-sari")).await?.unwrap().suspended);

    push_event(&app, &platform.event_token("sub-sari", "account-restored", json!({})))
        .await
        .assert_status(202);
    assert!(!User::first_where(User::sub.eq("sub-sari")).await?.unwrap().suspended);

    Ok(())
}

#[laravel::test(app = create)]
async fn a_deletion_closes_sessions_and_tells_the_application(app: Application) -> laravel::Result<()> {
    let platform = platform();
    let _fake = platform.serve();
    let signed_in = sign_in(&app, &platform, "sub-sari").await;

    push_event(&app, &platform.event_token("sub-sari", "account-deleted", json!({})))
        .await
        .assert_status(202);

    app.get("/dashboard")
        .with_cookies_from(&signed_in)
        .await
        .assert_redirect();
    assert!(User::first_where(User::sub.eq("sub-sari")).await?.unwrap().deleted);

    Ok(())
}

#[laravel::test(app = create)]
async fn an_updated_account_is_fetched_again_on_the_next_request_without_waiting_a_minute(
    app: Application,
) -> laravel::Result<()> {
    let platform = platform();
    let _fake = platform.serve();
    let signed_in = sign_in(&app, &platform, "sub-sari").await;
    platform.rename("sub-sari", "Sari Kusuma");

    push_event(
        &app,
        &platform.event_token("sub-sari", "account-updated", json!({ "changed": ["name"] })),
    )
    .await
    .assert_status(202);
    app.get("/dashboard").with_cookies_from(&signed_in).await.assert_ok();

    assert_eq!(
        User::first_where(User::sub.eq("sub-sari")).await?.unwrap().name,
        "Sari Kusuma"
    );

    // Once is enough: the next request does not ask again.
    let asked = platform.userinfo_calls();
    app.get("/dashboard").with_cookies_from(&signed_in).await.assert_ok();
    assert_eq!(platform.userinfo_calls(), asked);

    Ok(())
}

#[laravel::test(app = create)]
async fn losing_all_access_signs_the_person_out_but_a_change_only_refreshes(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let signed_in = sign_in(&app, &platform, "sub-sari").await;

    push_event(
        &app,
        &platform.event_token("sub-sari", "access-changed", json!({ "tenants": ["toko-sari"] })),
    )
    .await
    .assert_status(202);
    app.get("/dashboard").with_cookies_from(&signed_in).await.assert_ok();

    push_event(
        &app,
        &platform.event_token("sub-sari", "access-changed", json!({ "tenants": [] })),
    )
    .await
    .assert_status(202);
    app.get("/dashboard")
        .with_cookies_from(&signed_in)
        .await
        .assert_redirect();
}

#[laravel::test(app = create)]
async fn events_the_package_does_not_know_are_accepted_and_ignored(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let signed_in = sign_in(&app, &platform, "sub-sari").await;

    push_event(&app, &platform.event_token("sub-sari", "ping", json!({})))
        .await
        .assert_status(202);
    push_event(&app, &platform.event_token("sub-sari", "something-newer", json!({})))
        .await
        .assert_status(202);

    app.get("/dashboard").with_cookies_from(&signed_in).await.assert_ok();
}

#[laravel::test(app = create)]
async fn an_event_with_a_bad_signature_changes_nothing(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let signed_in = sign_in(&app, &platform, "sub-sari").await;

    let forged = platform.sign_with(
        &json!({ "alg": "none", "typ": "JWT" }),
        &claims("sub-sari", "jti-forged"),
    );
    push_event(&app, &forged).await.assert_status(400);

    app.get("/dashboard").with_cookies_from(&signed_in).await.assert_ok();
}
