use app::actions::{accounts, oauth, oidc};
use app::jobs::{Notice, NotifyApplication};
use app::models::{OauthClient, User};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use laravel::http::client;
use laravel::queue;
use laravel::testing::prelude::*;
use serde_json::Value;

const CALLBACK: &str = "http://localhost:4001/callback";
const BACKCHANNEL: &str = "http://localhost:4001/backchannel-logout";
const EVENTS: &str = "http://localhost:4001/events";

async fn client_named(name: &str) -> laravel::Result<OauthClient> {
    let (client, _) = oauth::register_client(name, &[CALLBACK.to_owned()], None, true).await?;

    Ok(client)
}

async fn listening_client() -> laravel::Result<OauthClient> {
    let client = client_named("HRMS").await?;

    oauth::set_notification_uris(client, Some(BACKCHANNEL), Some(EVENTS)).await
}

async fn signed_in_person(client: &OauthClient) -> laravel::Result<User> {
    let user = User::factory().create().await?;
    let user = User::find_or_fail(user.id).await?;
    oauth::issue_tokens(client.id, user.id).await?;

    Ok(user)
}

fn part(token: &str, index: usize) -> Value {
    let part = token.split('.').nth(index).expect("a JWT");

    serde_json::from_slice(&URL_SAFE_NO_PAD.decode(part).expect("base64url")).expect("JSON")
}

fn told(client: &OauthClient, notice: Notice) -> impl Fn(&NotifyApplication) -> bool {
    let id = client.id;

    move |job| job.oauth_client_id == id && job.notice == notice
}

#[laravel::test]
async fn logging_out_tells_every_application_that_listens(app: Application) -> laravel::Result<()> {
    let client = listening_client().await?;
    let user = signed_in_person(&client).await?;
    oauth::issue_tokens(client_named("Diam").await?.id, user.id).await?;
    let queue = queue::fake();

    app.post("/logout").acting_as(&user).await.assert_redirect();

    queue.assert_pushed_times::<NotifyApplication>(1);
    let expected = told(&client, Notice::LoggedOut);
    queue.assert_pushed_where::<NotifyApplication>(|job| expected(job));

    Ok(())
}

#[laravel::test]
async fn the_logout_token_is_signed_and_names_the_user(app: Application) -> laravel::Result<()> {
    let client = listening_client().await?;
    let user = signed_in_person(&client).await?;
    let http = client::fake();

    app.job(NotifyApplication {
        oauth_client_id: client.id,
        subject: user.public_id.to_string(),
        notice: Notice::LoggedOut,
    })
    .await
    .assert_succeeded();

    let sent = http.sent();
    assert_eq!(sent[0].url(), BACKCHANNEL);
    let token = sent[0].data()["logout_token"]
        .as_str()
        .expect("a logout token")
        .to_owned();
    let claims = oidc::read_own(&token).await?.expect("signed by ESAS");

    assert_eq!(part(&token, 0)["typ"], "logout+jwt");
    assert_eq!(claims["sub"], user.public_id.to_string());
    assert_eq!(claims["aud"], client.client_id);
    assert_eq!(claims["iss"], oidc::issuer());
    assert!(claims["jti"].is_string());
    assert!(claims["events"]["http://schemas.openid.net/event/backchannel-logout"].is_object());
    assert!(claims.get("nonce").is_none());

    Ok(())
}

#[laravel::test]
async fn account_changes_are_pushed_as_security_event_tokens(app: Application) -> laravel::Result<()> {
    let client = listening_client().await?;
    let user = signed_in_person(&client).await?;
    let http = client::fake();

    app.job(NotifyApplication {
        oauth_client_id: client.id,
        subject: user.public_id.to_string(),
        notice: Notice::Updated {
            changed: vec!["email".to_owned()],
        },
    })
    .await
    .assert_succeeded();

    let sent = http.sent();
    assert_eq!(sent[0].url(), EVENTS);
    assert!(sent[0].has_header("content-type", "application/secevent+jwt"));
    let token = String::from_utf8(sent[0].body().to_vec())?;
    let claims = oidc::read_own(&token).await?.expect("signed by ESAS");
    assert_eq!(part(&token, 0)["typ"], "secevent+jwt");
    assert_eq!(claims["sub"], user.public_id.to_string());
    assert_eq!(
        claims["events"]["urn:esas:event:account-updated"],
        json!({ "changed": ["email"] })
    );

    Ok(())
}

/// The queue retries a job that fails, so a refusal must not count as delivered.
#[laravel::test]
async fn a_refused_delivery_is_a_failure(app: Application) -> laravel::Result<()> {
    let client = listening_client().await?;
    let user = signed_in_person(&client).await?;
    let _http = client::fake().with("*", 503);

    app.job(NotifyApplication {
        oauth_client_id: client.id,
        subject: user.public_id.to_string(),
        notice: Notice::Suspended,
    })
    .await
    .assert_failed();

    Ok(())
}

#[laravel::test]
async fn suspending_restoring_and_renaming_are_announced(app: Application) -> laravel::Result<()> {
    let client = listening_client().await?;
    let user = signed_in_person(&client).await?;
    let queue = queue::fake();

    app.put("/account")
        .acting_as(&user)
        .form([("name", "Nama Baru")])
        .await
        .assert_redirect();
    accounts::suspend(User::find_or_fail(user.id).await?).await?;
    accounts::unsuspend(User::find_or_fail(user.id).await?).await?;

    for notice in [
        Notice::Updated {
            changed: vec!["name".to_owned()],
        },
        Notice::LoggedOut,
        Notice::Suspended,
        Notice::Restored,
    ] {
        let expected = told(&client, notice);
        queue.assert_pushed_where::<NotifyApplication>(|job| expected(job));
    }

    Ok(())
}

#[laravel::test]
async fn notices_only_go_to_safe_addresses(_app: Application) -> laravel::Result<()> {
    let client = client_named("HRMS").await?;

    assert!(
        oauth::set_notification_uris(client, Some("http://hrms.example.com/logout"), None)
            .await
            .is_err()
    );

    Ok(())
}
