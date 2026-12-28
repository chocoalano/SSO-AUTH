use app::actions::oauth;
use app::models::{OauthClient, User};
use laravel::testing::prelude::*;

#[laravel::test]
async fn a_client_can_be_registered_from_the_console(app: Application) -> laravel::Result<()> {
    app.command("sso:client HRMS --redirect http://localhost:4001/callback")
        .await
        .assert_successful()
        .assert_output_contains("client_secret");

    app.assert_database_has("oauth_clients", json!({ "name": "HRMS" }))
        .await;

    Ok(())
}

#[laravel::test]
async fn plain_http_redirects_are_only_allowed_for_localhost(app: Application) -> laravel::Result<()> {
    app.command("sso:client HRMS --redirect http://hrms.example.com/callback")
        .await
        .assert_failed();

    app.assert_database_count("oauth_clients", 0).await;
    assert!(OauthClient::all().await?.is_empty());

    Ok(())
}

#[laravel::test]
async fn suspending_a_user_ends_their_access_until_they_are_restored(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let (client, _) =
        oauth::register_client("HRMS", &["http://localhost:4001/callback".to_owned()], None, true).await?;
    let tokens = oauth::issue_tokens(client.id, user.id).await?;

    app.command(&format!("users:suspend {}", user.email))
        .await
        .assert_successful();

    assert!(User::find_or_fail(user.id).await?.is_suspended());
    app.get("/api/oauth/userinfo")
        .token(&tokens.access_token)
        .await
        .assert_unauthorized();

    app.command(&format!("users:unsuspend {}", user.email))
        .await
        .assert_successful();

    assert!(!User::find_or_fail(user.id).await?.is_suspended());

    Ok(())
}
