mod common;

use common::{create, platform, sign_in};
use laravel::testing::prelude::*;

#[laravel::test(app = create)]
async fn an_application_gets_the_access_token_of_the_person_using_it(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let signed_in = sign_in(&app, &platform, "sub-sari").await;

    let response = app.get("/token").with_cookies_from(&signed_in).await;

    response.assert_ok().assert_json_path("token", "access-2");
    assert_eq!(platform.refresh_calls(), 0);
}

#[laravel::test(app = create)]
async fn a_token_about_to_run_out_is_renewed_before_it_is_handed_over(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let signed_in = sign_in(&app, &platform, "sub-sari").await;

    // Thirty of its 900 seconds left: still good for `Verify`, too short to send on.
    app.travel(870.seconds());
    let response = app.get("/token").with_cookies_from(&signed_in).await;

    response.assert_ok().assert_json_path("token", "access-3");
    assert_eq!(platform.refresh_calls(), 1);
}

#[laravel::test(app = create)]
async fn there_is_no_token_when_the_platform_will_not_renew_it(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let signed_in = sign_in(&app, &platform, "sub-sari").await;
    platform.refuse_refresh_tokens();

    app.travel(870.seconds());
    let response = app.get("/token").with_cookies_from(&signed_in).await;

    response.assert_ok().assert_json_path("token", serde_json::Value::Null);
}
