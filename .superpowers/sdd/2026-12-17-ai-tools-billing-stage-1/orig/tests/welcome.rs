use app::models::User;
use laravel::testing::prelude::*;

#[laravel::test]
async fn the_landing_page_describes_itself_to_search_engines(app: Application) {
    app.get("/").await.assert_ok().assert_head().has("description");
}

#[laravel::test]
async fn visitors_are_offered_to_register(app: Application) {
    app.get("/")
        .await
        .assert_inertia()
        .component("Welcome")
        .equals("signedIn", false);
}

#[laravel::test]
async fn signed_in_users_are_offered_their_account(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("signedIn", true);

    Ok(())
}
