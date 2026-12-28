use app::actions::oauth;
use app::jobs::{Notice, NotifyApplication};
use app::mail::SecurityNotice;
use app::models::{OauthClient, Passkey, SocialAccount, User};
use laravel::model::create;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::{mail, queue};

const CALLBACK: &str = "http://localhost:4001/callback";

async fn confidential_client() -> laravel::Result<(OauthClient, String)> {
    let (client, secret) = oauth::register_client("HRMS", &[CALLBACK.to_owned()], None, true).await?;

    Ok((client, secret.expect("a secret")))
}

async fn reload(client: &OauthClient) -> laravel::Result<OauthClient> {
    OauthClient::find_or_fail(client.id).await
}

/// Revoking an unknown token changes nothing, so it only shows whether the client was recognised.
async fn presents(app: &Application, client: &OauthClient, secret: &str) -> TestResponse {
    app.post("/api/oauth/revoke")
        .form([
            ("client_id", client.client_id.as_str()),
            ("client_secret", secret),
            ("token", "tidak-ada"),
        ])
        .await
}

#[laravel::test]
async fn a_rotated_secret_replaces_the_old_one_after_a_day(app: Application) -> laravel::Result<()> {
    let (client, old) = confidential_client().await?;

    let new = oauth::rotate_secret(reload(&client).await?, false).await?;

    assert_ne!(new, old);
    presents(&app, &client, &new).await.assert_ok();
    presents(&app, &client, &old).await.assert_ok();

    app.travel(25.hours());

    presents(&app, &client, &new).await.assert_ok();
    presents(&app, &client, &old).await.assert_unauthorized();

    Ok(())
}

#[laravel::test]
async fn a_leaked_secret_stops_at_once_and_its_tokens_with_it(app: Application) -> laravel::Result<()> {
    let (client, old) = confidential_client().await?;
    let client = oauth::set_notification_uris(client, Some("http://localhost:4001/backchannel-logout"), None).await?;
    let user = User::factory().create().await?;
    let token = oauth::issue_tokens(client.id, user.id).await?.access_token;
    // A rotation shortly before the leak was noticed must not leave an older secret working.
    let leaked = oauth::rotate_secret(reload(&client).await?, false).await?;
    let queue = queue::fake();

    let new = oauth::rotate_secret(reload(&client).await?, true).await?;

    presents(&app, &client, &new).await.assert_ok();
    presents(&app, &client, &leaked).await.assert_unauthorized();
    presents(&app, &client, &old).await.assert_unauthorized();
    app.get("/api/oauth/userinfo").token(&token).await.assert_unauthorized();
    queue.assert_pushed_where::<NotifyApplication>(|job| job.notice == Notice::LoggedOut);

    Ok(())
}

#[laravel::test]
async fn the_operator_rotates_and_lists_secrets(app: Application) -> laravel::Result<()> {
    let (client, old) = confidential_client().await?;

    app.command(&format!("sso:rotate-secret {}", client.client_id))
        .await
        .assert_successful()
        .assert_output_contains("client_secret=");
    app.command("sso:clients")
        .await
        .assert_successful()
        .assert_output_contains(&client.client_id)
        .assert_output_contains("HRMS")
        .assert_output_missing(&old);

    Ok(())
}

#[laravel::test]
async fn there_is_no_secret_to_rotate_for_a_public_client(app: Application) -> laravel::Result<()> {
    let (client, _) = oauth::register_client("Ponsel", &[CALLBACK.to_owned()], None, false).await?;

    app.command(&format!("sso:rotate-secret {}", client.client_id))
        .await
        .assert_failed();
    app.command("sso:rotate-secret tidak-ada").await.assert_failed();

    assert!(reload(&client).await?.secret_hash.is_none());

    Ok(())
}

/// An account into which a thief has put their own ways back, with the thief signed in.
async fn taken_over(app: &Application) -> laravel::Result<(User, TestResponse, String)> {
    let user = User::factory().create().await?;
    let thief = app
        .post("/login")
        .form([("email", user.email.as_str()), ("password", "password")])
        .await;
    thief.assert_redirect_to("/tenants");
    create!(Passkey {
        user_id: user.id,
        name: "Ponsel pencuri",
        credential_id: "pencuri",
        public_key: "kunci",
        algorithm: -7,
        sign_count: 0,
    })
    .await?;
    create!(SocialAccount {
        user_id: user.id,
        provider: "google",
        provider_user_id: "pencuri",
    })
    .await?;
    let client = confidential_client().await?.0;
    let token = oauth::issue_tokens(client.id, user.id).await?.access_token;

    Ok((User::find_or_fail(user.id).await?, thief, token))
}

#[laravel::test]
async fn securing_an_account_shuts_every_way_the_thief_had(app: Application) -> laravel::Result<()> {
    let (user, thief, token) = taken_over(&app).await?;
    let mail = mail::fake();

    app.command(&format!("users:secure {}", user.email))
        .await
        .assert_successful();

    app.get("/account")
        .with_cookies_from(&thief)
        .await
        .assert_redirect_to("/login");
    app.post("/login")
        .form([("email", user.email.as_str()), ("password", "password")])
        .await
        .assert_guest();
    app.get("/api/oauth/userinfo").token(&token).await.assert_unauthorized();
    app.assert_database_count("passkeys", 0).await;
    app.assert_database_count("social_accounts", 0).await;
    app.assert_database_has(
        "audit_events",
        json!({ "action": "account_secured", "user_id": user.id }),
    )
    .await;
    mail.assert_queued_where::<SecurityNotice>(|notice| notice.has_to(&user.email));

    Ok(())
}

#[laravel::test]
async fn securing_can_give_the_account_back_its_owners_address(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    User::factory()
        .state(|user, _| user.email("terpakai@example.com"))
        .create()
        .await?;

    app.command(&format!("users:secure {} --email terpakai@example.com", user.email))
        .await
        .assert_failed();
    app.command(&format!("users:secure {} --email bukan-alamat", user.email))
        .await
        .assert_failed();
    app.command(&format!("users:secure {} --email Pemilik@Example.com", user.email))
        .await
        .assert_successful();

    let user = User::find_or_fail(user.id).await?;
    assert_eq!(user.email, "pemilik@example.com");
    // The owner proves the address by setting a password through it.
    assert!(user.email_verified_at.is_none());

    Ok(())
}
