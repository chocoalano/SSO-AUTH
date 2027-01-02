mod common;

use common::{create, platform};
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;
use sso_sas::{Expect, SsoConfig, verify_signed};

const SUPPORT: Expect = Expect {
    typ: "support+jwt",
    longest_life_seconds: 300,
};

fn header(typ: &str) -> Value {
    json!({ "alg": "RS256", "typ": typ, "kid": "test-key" })
}

fn claims() -> Value {
    let now = laravel::now().timestamp().as_second();

    json!({
        "iss": FakePlatform::URL,
        "aud": FakePlatform::CLIENT_ID,
        "sub": "operator-1",
        "iat": now,
        "exp": now + 300,
        "jti": "jti-1",
    })
}

async fn check(token: &str) -> Option<Value> {
    let config = laravel::config::config();

    verify_signed(token, config.section::<SsoConfig>(), &SUPPORT)
        .await
        .expect("the check itself does not fail")
}

#[laravel::test(app = create)]
async fn a_fresh_token_of_the_expected_type_is_returned(_app: Application) {
    let platform = platform();
    let _fake = platform.serve();

    let token = platform.sign_with(&header("support+jwt"), &claims());
    let returned = check(&token).await.expect("a good token is accepted");

    assert_eq!(returned["sub"], "operator-1");
    assert_eq!(returned["jti"], "jti-1");
}

#[laravel::test(app = create)]
async fn an_expired_token_is_refused(app: Application) {
    app.freeze_second();
    let platform = platform();
    let _fake = platform.serve();

    let token = platform.sign_with(&header("support+jwt"), &claims());
    assert!(check(&token).await.is_some());

    app.travel(301.seconds());
    assert!(check(&token).await.is_none(), "past its expiry");
}

#[laravel::test(app = create)]
async fn a_token_at_its_expiry_second_is_refused_without_any_leeway(app: Application) {
    app.freeze_second();
    let platform = platform();
    let _fake = platform.serve();

    let token = platform.sign_with(&header("support+jwt"), &claims());

    app.travel(299.seconds());
    assert!(check(&token).await.is_some(), "one second before");

    app.travel(1.seconds());
    assert!(check(&token).await.is_none(), "at the expiry second itself");
}

#[laravel::test(app = create)]
async fn a_token_without_exp_is_refused(_app: Application) {
    let platform = platform();
    let _fake = platform.serve();

    let mut without = claims();
    without.as_object_mut().unwrap().remove("exp");
    assert!(
        check(&platform.sign_with(&header("support+jwt"), &without))
            .await
            .is_none()
    );

    let mut not_a_number = claims();
    not_a_number["exp"] = json!("soon");
    assert!(
        check(&platform.sign_with(&header("support+jwt"), &not_a_number))
            .await
            .is_none()
    );
}

#[laravel::test(app = create)]
async fn a_token_without_iat_is_refused(_app: Application) {
    let platform = platform();
    let _fake = platform.serve();

    let mut without = claims();
    without.as_object_mut().unwrap().remove("iat");

    assert!(
        check(&platform.sign_with(&header("support+jwt"), &without))
            .await
            .is_none()
    );
}

#[laravel::test(app = create)]
async fn a_token_living_longer_than_allowed_is_refused(_app: Application) {
    let platform = platform();
    let _fake = platform.serve();

    let mut edge = claims();
    edge["exp"] = json!(edge["iat"].as_i64().unwrap() + 300);
    assert!(
        check(&platform.sign_with(&header("support+jwt"), &edge))
            .await
            .is_some()
    );

    let mut long = claims();
    long["exp"] = json!(long["iat"].as_i64().unwrap() + 301);
    assert!(
        check(&platform.sign_with(&header("support+jwt"), &long))
            .await
            .is_none()
    );

    let mut day = claims();
    day["exp"] = json!(day["iat"].as_i64().unwrap() + 86_400);
    assert!(check(&platform.sign_with(&header("support+jwt"), &day)).await.is_none());
}

#[laravel::test(app = create)]
async fn a_token_of_another_type_is_refused(_app: Application) {
    let platform = platform();
    let _fake = platform.serve();

    for typ in ["JWT", "logout+jwt", "at+jwt", "SUPPORT+JWT", ""] {
        assert!(
            check(&platform.sign_with(&header(typ), &claims())).await.is_none(),
            "typ {typ:?}"
        );
    }

    let no_typ = json!({ "alg": "RS256", "kid": "test-key" });
    assert!(check(&platform.sign_with(&no_typ, &claims())).await.is_none());
}

#[laravel::test(app = create)]
async fn a_token_for_another_audience_or_issuer_is_refused(_app: Application) {
    let platform = platform();
    let _fake = platform.serve();

    let mut candidate = claims();
    candidate["aud"] = json!(FakePlatform::CANDIDATE_CLIENT_ID);
    assert!(
        check(&platform.sign_with(&header("support+jwt"), &candidate))
            .await
            .is_none()
    );

    let mut other = claims();
    other["aud"] = json!("another-application");
    assert!(
        check(&platform.sign_with(&header("support+jwt"), &other))
            .await
            .is_none()
    );

    let mut nobody = claims();
    nobody.as_object_mut().unwrap().remove("aud");
    assert!(
        check(&platform.sign_with(&header("support+jwt"), &nobody))
            .await
            .is_none()
    );

    let mut listed = claims();
    listed["aud"] = json!([FakePlatform::CANDIDATE_CLIENT_ID, FakePlatform::CLIENT_ID]);
    assert!(
        check(&platform.sign_with(&header("support+jwt"), &listed))
            .await
            .is_some(),
        "a list that names this client is still for it"
    );

    let mut issuer = claims();
    issuer["iss"] = json!("https://evil.example.test");
    assert!(
        check(&platform.sign_with(&header("support+jwt"), &issuer))
            .await
            .is_none()
    );

    let mut no_issuer = claims();
    no_issuer.as_object_mut().unwrap().remove("iss");
    assert!(
        check(&platform.sign_with(&header("support+jwt"), &no_issuer))
            .await
            .is_none()
    );
}

#[laravel::test(app = create)]
async fn a_forged_signature_alg_none_or_unknown_kid_is_refused(_app: Application) {
    let platform = platform();
    let _fake = platform.serve();

    let none = json!({ "alg": "none", "typ": "support+jwt", "kid": "test-key" });
    assert!(check(&platform.sign_with(&none, &claims())).await.is_none());

    let hs256 = json!({ "alg": "HS256", "typ": "support+jwt", "kid": "test-key" });
    assert!(check(&platform.sign_with(&hs256, &claims())).await.is_none());

    let unknown = json!({ "alg": "RS256", "typ": "support+jwt", "kid": "some-other-key" });
    assert!(check(&platform.sign_with(&unknown, &claims())).await.is_none());

    let no_kid = json!({ "alg": "RS256", "typ": "support+jwt" });
    assert!(check(&platform.sign_with(&no_kid, &claims())).await.is_none());

    let good = platform.sign_with(&header("support+jwt"), &claims());
    let mut parts: Vec<&str> = good.split('.').collect();
    let other = platform.sign_with(&header("support+jwt"), &json!({ "sub": "someone-else" }));
    let payload = other.split('.').nth(1).unwrap();
    parts[1] = payload;
    assert!(
        check(&parts.join(".")).await.is_none(),
        "a payload swapped under the signature"
    );

    assert!(check("not-a-jwt").await.is_none());
    assert!(check("").await.is_none());
}

#[laravel::test(app = create)]
async fn a_token_issued_in_the_future_is_refused(app: Application) {
    app.freeze_second();
    let platform = platform();
    let _fake = platform.serve();

    let now = laravel::now().timestamp().as_second();

    let mut soon = claims();
    soon["iat"] = json!(now + 30);
    soon["exp"] = json!(now + 330);
    assert!(
        check(&platform.sign_with(&header("support+jwt"), &soon))
            .await
            .is_some(),
        "thirty seconds of clock difference is forgiven"
    );

    let mut later = claims();
    later["iat"] = json!(now + 31);
    later["exp"] = json!(now + 331);
    assert!(
        check(&platform.sign_with(&header("support+jwt"), &later))
            .await
            .is_none()
    );

    let mut tomorrow = claims();
    tomorrow["iat"] = json!(now + 86_400);
    tomorrow["exp"] = json!(now + 86_400 + 300);
    assert!(
        check(&platform.sign_with(&header("support+jwt"), &tomorrow))
            .await
            .is_none()
    );
}
