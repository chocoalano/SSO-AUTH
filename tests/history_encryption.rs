//! Pages with secrets are kept unreadable in the browser's history, wherever a browser can do that.

use app::actions::panda_licenses::{self, Details};
use app::models::{Edition, User};
use laravel::testing::prelude::*;

const SECRET: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";

fn over_https() -> Application {
    app::testing::configure()
        .with_env("APP_URL", "https://masuk.example.id")
        .create()
}

fn over_http() -> Application {
    app::testing::configure()
        .with_env("APP_URL", "http://192.168.1.10:8000")
        .create()
}

/// Whether the account page and a license page ask the browser to encrypt them.
async fn asks(app: &Application) -> laravel::Result<[bool; 2]> {
    let admin = User::factory().with_two_factor(SECRET).superadmin().create().await?;
    let details = Details {
        edition: Edition::Single,
        name: "Toko Maju".to_owned(),
        email: "budi@tokomaju.id".to_owned(),
        domain: None,
    };
    let (license, _) = panda_licenses::issue(details, 1).await?;

    let mut asks = [false; 2];
    let pages = [
        "/account".to_owned(),
        format!("/superadmin/panda-licenses/{}", license.id),
    ];
    for (asked, page) in asks.iter_mut().zip(pages) {
        let shown = app.get(&page).acting_as(&admin).await;
        shown.assert_ok();
        *asked = shown.text().contains(r#""encryptHistory":true"#);
    }

    Ok(asks)
}

#[laravel::test(app = over_https)]
async fn pages_with_secrets_are_encrypted_over_https(app: Application) -> laravel::Result<()> {
    assert_eq!(asks(&app).await?, [true, true]);

    Ok(())
}

#[laravel::test(app = over_http)]
async fn they_still_open_over_plain_http(app: Application) -> laravel::Result<()> {
    assert_eq!(asks(&app).await?, [false, false]);

    Ok(())
}
