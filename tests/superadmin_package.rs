use app::actions::oidc;
use app::models::User;
use laravel::testing::prelude::*;

const SECRET: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";

async fn superadmin() -> laravel::Result<User> {
    let user = User::factory().with_two_factor(SECRET).superadmin().create().await?;

    User::find_or_fail(user.id).await
}

#[laravel::test]
async fn the_guide_for_developers_shows_this_platforms_own_addresses(app: Application) -> laravel::Result<()> {
    let admin = superadmin().await?;
    let issuer = oidc::issuer();

    app.get("/superadmin/package")
        .acting_as(&admin)
        .await
        .assert_inertia()
        .component("superadmin/Package")
        .equals("platform.url", issuer.as_str())
        .equals("platform.authorize", format!("{issuer}/oauth/authorize"))
        .equals("platform.token", format!("{issuer}/api/oauth/token"))
        .equals("platform.userinfo", format!("{issuer}/api/oauth/userinfo"))
        .equals("platform.keys", format!("{issuer}/.well-known/jwks.json"))
        .equals("platform.logout", format!("{issuer}/oauth/logout"));

    Ok(())
}

#[laravel::test]
async fn nobody_but_a_superadmin_can_read_it(app: Application) -> laravel::Result<()> {
    let someone = User::factory().create().await?;

    app.get("/superadmin/package").await.assert_redirect_to("/login");
    app.get("/superadmin/package")
        .acting_as(&someone)
        .await
        .assert_not_found();

    Ok(())
}
