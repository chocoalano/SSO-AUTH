//! The icons, manifest and pictures in `public/`, as browsers, link previews and mail clients get
//! them.

use app::mail::PasswordResetLink;
use laravel::mail;
use laravel::testing::prelude::*;
use serde_json::Value;

#[laravel::test]
async fn every_page_carries_the_icons_and_a_link_preview(app: Application) {
    for page in ["/", "/login", "/tidak-ada"] {
        app.get(page)
            .await
            .assert_head()
            .link("icon", "/favicon.ico")
            .link("icon", "/favicon-16x16.png")
            .link("icon", "/favicon-32x32.png")
            .link("icon", "/favicon.svg")
            .link("apple-touch-icon", "/apple-touch-icon.png")
            .link("manifest", "/site.webmanifest")
            .meta("og:image", &laravel::url::to("/brand/og-image.jpg"))
            .meta("twitter:card", "summary_large_image");
    }
}

#[laravel::test]
async fn every_icon_and_picture_is_served_as_what_it_is(app: Application) {
    for (path, kind) in [
        ("/favicon.ico", "image/"),
        ("/favicon-16x16.png", "image/png"),
        ("/favicon-32x32.png", "image/png"),
        ("/favicon.svg", "image/svg+xml"),
        ("/apple-touch-icon.png", "image/png"),
        ("/brand/garuda-mark-on-light.svg", "image/svg+xml"),
        ("/brand/garuda-mark-on-dark.svg", "image/svg+xml"),
        ("/brand/garuda-emerald.webp", "image/webp"),
        ("/brand/og-image.jpg", "image/jpeg"),
    ] {
        app.get(path)
            .await
            .assert_ok()
            .assert_header_contains("content-type", kind);
    }

    let manifest: Value = app.get("/site.webmanifest").await.assert_ok().json();
    let icons = manifest["icons"].as_array().expect("icons");
    assert!(!icons.is_empty());
    for icon in icons {
        let path = icon["src"].as_str().expect("a path").trim_start_matches('.');
        app.get(path)
            .await
            .assert_ok()
            .assert_header_contains("content-type", "image/png");
    }
}

#[laravel::test]
async fn emails_open_with_the_logo_and_the_name(_app: Application) -> laravel::Result<()> {
    let email = mail::render(PasswordResetLink {
        app_name: "Acme Suite".to_owned(),
        name: "Budi".to_owned(),
        url: "https://acme.test/reset".to_owned(),
    })?;

    let html = email.html().expect("an HTML body");
    assert!(html.contains(&laravel::url::to("/apple-touch-icon.png")), "{html}");
    assert!(!email.text().expect("a text body").contains("apple-touch-icon"));

    Ok(())
}
