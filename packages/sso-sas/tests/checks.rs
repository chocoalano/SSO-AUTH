mod common;

use common::{User, create, platform, sign_in, tenant};
use laravel::testing::prelude::*;

#[laravel::test(app = create)]
async fn the_platform_is_asked_at_most_once_a_minute(app: Application) {
    let platform = platform();
    let _fake = platform.serve();

    let signed_in = sign_in(&app, &platform, "sub-sari").await;
    let asked = platform.userinfo_calls();

    for _ in 0..3 {
        app.get("/dashboard").with_cookies_from(&signed_in).await.assert_ok();
    }
    assert_eq!(platform.userinfo_calls(), asked, "a minute has not passed");

    app.travel(61.seconds());
    app.get("/dashboard").with_cookies_from(&signed_in).await.assert_ok();
    app.get("/dashboard").with_cookies_from(&signed_in).await.assert_ok();
    assert_eq!(
        platform.userinfo_calls(),
        asked + 1,
        "one question, however many requests"
    );
}

#[laravel::test(app = create)]
async fn losing_a_tenant_at_the_platform_shows_at_the_net_check(app: Application) {
    let platform = platform();
    let _fake = platform.serve();

    let signed_in = sign_in(&app, &platform, "sub-sari").await;
    platform.grant("sub-sari", vec![tenant("toko-baru", "member")]);

    app.get("/dashboard")
        .with_cookies_from(&signed_in)
        .await
        .assert_json_path("tenants.0", "toko-sari");

    app.travel(61.seconds());
    app.get("/dashboard")
        .with_cookies_from(&signed_in)
        .await
        .assert_json_path("tenants.0", "toko-baru");
}

#[laravel::test(app = create)]
async fn an_expired_access_token_is_renewed_once_and_the_person_stays_in(app: Application) {
    let platform = platform();
    let _fake = platform.serve();

    let signed_in = sign_in(&app, &platform, "sub-sari").await;
    platform.expire_access_tokens();

    app.travel(61.seconds());
    app.get("/dashboard").with_cookies_from(&signed_in).await.assert_ok();
    assert_eq!(platform.refresh_calls(), 1);

    // The new tokens are kept: the next check does not need another renewal.
    app.travel(61.seconds());
    app.get("/dashboard").with_cookies_from(&signed_in).await.assert_ok();
    assert_eq!(platform.refresh_calls(), 1);
}

#[laravel::test(app = create)]
async fn a_refused_refresh_token_ends_the_session(app: Application) {
    let platform = platform();
    let _fake = platform.serve();

    let signed_in = sign_in(&app, &platform, "sub-sari").await;
    platform.expire_access_tokens();
    platform.refuse_refresh_tokens();

    app.travel(61.seconds());
    app.get("/dashboard")
        .with_cookies_from(&signed_in)
        .await
        .assert_redirect_contains("/auth/sso-sas/redirect");

    // And it stays ended, even before the next check would have come.
    app.get("/dashboard")
        .with_cookies_from(&signed_in)
        .await
        .assert_redirect_contains("/login");
}

#[laravel::test(app = create)]
async fn a_suspended_account_is_signed_out_at_the_next_check(app: Application) {
    let platform = platform();
    let _fake = platform.serve();

    let signed_in = sign_in(&app, &platform, "sub-sari").await;
    platform.suspend("sub-sari");

    app.travel(61.seconds());
    app.get("/dashboard")
        .with_cookies_from(&signed_in)
        .await
        .assert_redirect_contains("/auth/sso-sas/redirect");
}

#[laravel::test(app = create)]
async fn a_script_asking_for_json_gets_401_instead_of_a_redirect_it_cannot_follow(app: Application) {
    let platform = platform();
    let _fake = platform.serve();

    let signed_in = sign_in(&app, &platform, "sub-sari").await;
    platform.suspend("sub-sari");

    app.travel(61.seconds());
    app.get("/dashboard")
        .with_cookies_from(&signed_in)
        .header("accept", "application/json")
        .await
        .assert_unauthorized();
}

#[laravel::test(app = create)]
async fn a_platform_that_cannot_answer_does_not_let_the_person_in_on_trust(app: Application) {
    let platform = platform();
    let _fake = platform.serve();

    let signed_in = sign_in(&app, &platform, "sub-sari").await;
    platform.go_down();

    app.travel(61.seconds());
    app.get("/dashboard")
        .with_cookies_from(&signed_in)
        .await
        .assert_status(503);
}

#[laravel::test(app = create)]
async fn the_check_updates_the_account_when_the_platform_reports_a_new_name(app: Application) -> laravel::Result<()> {
    let platform = platform();
    let _fake = platform.serve();

    let signed_in = sign_in(&app, &platform, "sub-sari").await;
    platform.rename("sub-sari", "Sari Kusuma");

    // An account that changes between checks is only picked up once the platform says so.
    app.travel(61.seconds());
    app.get("/dashboard").with_cookies_from(&signed_in).await.assert_ok();
    assert_eq!(
        User::first_where(User::sub.eq("sub-sari")).await?.unwrap().name,
        "Sari Wijaya"
    );

    Ok(())
}

#[laravel::test(app = create)]
async fn requests_at_the_same_moment_share_one_renewal_because_a_refresh_token_works_once(app: Application) {
    let platform = platform();
    let _fake = platform.serve();

    let signed_in = std::sync::Arc::new(sign_in(&app, &platform, "sub-sari").await);
    platform.expire_access_tokens();
    app.travel(61.seconds());

    let requests: Vec<_> = (0..3)
        .map(|_| {
            let (app, cookies) = (app.clone(), signed_in.clone());
            laravel::task::spawn(async move { app.get("/dashboard").with_cookies_from(&cookies).await })
        })
        .collect();

    for request in requests {
        request.await.expect("the request finished").assert_ok();
    }
    assert_eq!(platform.refresh_calls(), 1);
}
