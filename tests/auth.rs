use app::mail::{AccountExists, PasswordResetLink, SecurityNotice, VerificationLink};
use app::models::User;
use laravel::mail;
use laravel::testing::prelude::*;

#[laravel::test]
async fn the_auth_pages_render(app: Application) {
    app.get("/register").await.assert_inertia().component("auth/Register");
    app.get("/login").await.assert_inertia().component("auth/Login");
    app.get("/forgot-password")
        .await
        .assert_inertia()
        .component("auth/ForgotPassword");
}

#[laravel::test]
async fn visitors_can_register_and_receive_a_verification_link(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();

    app.post("/register")
        .form([
            ("name", "Budi"),
            ("email", "Budi@Example.com"),
            ("password", "rahasia-sekali"),
            ("password_confirmation", "rahasia-sekali"),
        ])
        .await
        .assert_redirect_to("/login")
        .assert_guest();

    app.assert_database_has("users", json!({ "email": "budi@example.com" }))
        .await;
    app.assert_database_has("audit_events", json!({ "action": "register" }))
        .await;
    mail.assert_queued_where::<VerificationLink>(|email| email.has_to("budi@example.com"));

    Ok(())
}

#[laravel::test]
async fn registering_a_taken_email_looks_the_same_and_tells_the_owner(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory().create().await?;
    let register = || {
        app.post("/register").form([
            ("name", "Orang Lain"),
            ("email", user.email.as_str()),
            ("password", "rahasia-sekali"),
            ("password_confirmation", "rahasia-sekali"),
        ])
    };

    register().await.assert_redirect_to("/login").assert_guest();
    register().await.assert_redirect_to("/login");

    app.assert_database_count("users", 1).await;
    assert_eq!(User::find_or_fail(user.id).await?.name, user.name);
    assert!(mail.queued::<VerificationLink>().is_empty());
    // Once an hour, so the form can't be used to flood someone's inbox.
    assert_eq!(mail.queued::<AccountExists>().len(), 1);
    assert!(mail.queued::<AccountExists>()[0].has_to(&user.email));

    Ok(())
}

#[laravel::test]
async fn the_verification_link_verifies_the_email(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory().unverified().create().await?;

    app.post("/verify-email").acting_as(&user).await.assert_redirect();

    let emails = mail.queued::<VerificationLink>();

    app.get(&emails[0].mailable().url)
        .acting_as(&user)
        .await
        .assert_redirect_to("/tenants");

    assert!(User::find_or_fail(user.id).await?.email_verified_at.is_some());

    Ok(())
}

fn token_in(reset_url: &str) -> String {
    reset_url
        .split("/reset-password/")
        .nth(1)
        .and_then(|rest| rest.split('?').next())
        .expect("the link carries the token")
        .to_owned()
}

// The log mailer prints the text body on one line with newlines as `\n`, so a link that ends its
// line takes `\n\n...` with it when clicked in a terminal.
fn assert_links_stand_alone(text: &str, url: &str) {
    let after: Vec<&str> = text.split(url).skip(1).collect();
    assert!(!after.is_empty(), "{url} is missing from: {text}");
    assert!(after.iter().all(|rest| rest.starts_with(' ')), "{text}");
}

#[laravel::test]
async fn account_emails_are_in_indonesian_and_carry_the_application_name(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory().unverified().create().await?;

    app.post("/verify-email").acting_as(&user).await.assert_redirect();
    app.post("/forgot-password")
        .form([("email", user.email.as_str())])
        .await
        .assert_redirect();

    let verification = &mail.queued::<VerificationLink>()[0];
    assert_eq!(verification.subject(), "Verifikasi email akun Acme Suite Anda");
    assert!(verification.html().unwrap().contains("Verifikasi email saya"));
    assert!(verification.html().unwrap().contains("Acme Suite"));
    assert!(!verification.html().unwrap().contains("ESAS"));
    assert_links_stand_alone(verification.text().unwrap(), &verification.mailable().url);

    let reset = &mail.queued::<PasswordResetLink>()[0];
    assert_eq!(reset.subject(), "Atur ulang password akun Acme Suite Anda");
    assert!(reset.html().unwrap().contains("Buat password baru"));
    assert_links_stand_alone(reset.text().unwrap(), &reset.mailable().url);

    assert_eq!(laravel::config().mail.from.name(), Some("Acme Suite"));

    Ok(())
}

#[laravel::test]
async fn form_errors_are_in_indonesian(app: Application) {
    app.post("/register")
        .json(serde_json::json!({ "name": "", "email": "bukan-email", "password": "pendek", "password_confirmation": "beda" }))
        .await
        .assert_invalid_messages(&[
            ("name", "Nama wajib diisi."),
            ("email", "Masukkan alamat email yang valid."),
            ("password", "Password minimal 8 karakter."),
        ]);
}

#[laravel::test]
async fn users_can_log_in(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post("/login")
        .form([("email", user.email.as_str()), ("password", "password")])
        .await
        .assert_redirect_to("/tenants")
        .assert_authenticated_as(&user);

    Ok(())
}

#[laravel::test]
async fn a_wrong_password_is_rejected_and_audited(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post("/login")
        .form([("email", user.email.as_str()), ("password", "salah-total")])
        .from("/login")
        .await
        .assert_redirect_back_with_errors(&["email"])
        .assert_guest();

    app.assert_database_has("audit_events", json!({ "action": "login_failed" }))
        .await;

    Ok(())
}

#[laravel::test]
async fn repeated_failed_logins_are_throttled(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    for _ in 0..5 {
        app.post("/login")
            .form([("email", user.email.as_str()), ("password", "salah-total")])
            .await
            .assert_redirect();
    }

    app.post("/login")
        .form([("email", user.email.as_str()), ("password", "password")])
        .await
        .assert_too_many_requests();

    Ok(())
}

#[laravel::test]
async fn one_address_cannot_keep_guessing_across_many_emails(app: Application) -> laravel::Result<()> {
    app.freeze_time();
    let user = User::factory().create().await?;
    let sign_in = |email: String, password: &'static str| {
        app.post("/login")
            .form([("email", email), ("password", password.to_owned())])
    };

    for guess in 0..29 {
        sign_in(format!("tebakan{guess}@example.com"), "salah-total")
            .await
            .assert_redirect();
    }

    // Signing in to an account of one's own must not start the count again.
    sign_in(user.email.clone(), "password")
        .await
        .assert_redirect_to("/tenants");
    sign_in("tebakan29@example.com".to_owned(), "salah-total")
        .await
        .assert_redirect();

    sign_in(user.email.clone(), "password").await.assert_too_many_requests();

    Ok(())
}

#[laravel::test]
async fn one_account_cannot_be_guessed_from_many_addresses(app: Application) -> laravel::Result<()> {
    app.freeze_time();
    let mail = mail::fake();
    let user = User::factory().create().await?;
    let sign_in = |address: u8, password: &'static str| {
        app.post("/login")
            .with_ip([203, 0, 113, address])
            .from("/login")
            .form([("email", user.email.clone()), ("password", password.to_owned())])
    };

    for address in 0..30 {
        sign_in(address, "salah-total").await.assert_redirect();
    }
    sign_in(200, "password")
        .await
        .assert_redirect_back_with_errors(&["email"])
        .assert_guest();

    // The owner is never locked out for good: resetting the password starts the count again.
    app.post("/forgot-password")
        .form([("email", user.email.as_str())])
        .await
        .assert_redirect();
    let url = mail.queued::<PasswordResetLink>()[0].mailable().url.clone();
    app.post("/reset-password")
        .form([
            ("token", token_in(&url).as_str()),
            ("email", user.email.as_str()),
            ("password", "password-baru-123"),
            ("password_confirmation", "password-baru-123"),
        ])
        .await
        .assert_redirect_to("/login");

    sign_in(201, "password-baru-123").await.assert_authenticated_as(&user);

    Ok(())
}

#[laravel::test]
async fn guesses_sent_all_at_once_are_still_counted(app: Application) -> laravel::Result<()> {
    app.freeze_time();
    let user = User::factory().create().await?;
    let guess = || async {
        app.post("/login")
            .form([("email", user.email.as_str()), ("password", "salah-total")])
            .await
            .status()
            .as_u16()
    };

    let answers = tokio::join!(guess(), guess(), guess(), guess(), guess(), guess(), guess(), guess());
    let refused = [
        answers.0, answers.1, answers.2, answers.3, answers.4, answers.5, answers.6, answers.7,
    ]
    .iter()
    .filter(|status| **status == 429)
    .count();

    assert_eq!(refused, 3);

    Ok(())
}

#[laravel::test]
async fn a_failed_login_records_which_email_was_tried(app: Application) -> laravel::Result<()> {
    app.post("/login")
        .form([("email", "Korban@Example.com"), ("password", "salah-total")])
        .await
        .assert_redirect();

    app.assert_database_has(
        "audit_events",
        json!({ "action": "login_failed", "target": "korban@example.com" }),
    )
    .await;

    Ok(())
}

fn behind_a_proxy() -> Application {
    app::testing::configure()
        .with_env("TRUSTED_PROXIES", "127.0.0.1")
        .create()
}

#[laravel::test(app = behind_a_proxy)]
async fn the_visitor_s_address_is_taken_from_a_trusted_proxy(app: Application) {
    app.post("/login")
        .header("x-forwarded-for", "203.0.113.9")
        .form([("email", "siapa@example.com"), ("password", "salah-total")])
        .await
        .assert_redirect();

    app.assert_database_has("audit_events", json!({ "ip_address": "203.0.113.9" }))
        .await;
}

#[laravel::test]
async fn suspended_users_cannot_log_in(app: Application) -> laravel::Result<()> {
    let user = User::factory().suspended().create().await?;

    app.post("/login")
        .form([("email", user.email.as_str()), ("password", "password")])
        .from("/login")
        .await
        .assert_redirect_back_with_errors(&["email"])
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn a_suspended_user_with_a_live_session_is_signed_out(app: Application) -> laravel::Result<()> {
    let user = User::factory().suspended().create().await?;

    app.get("/account").acting_as(&user).await.assert_redirect_to("/login");

    Ok(())
}

#[laravel::test]
async fn users_can_reset_their_password(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory().create().await?;

    app.post("/forgot-password")
        .form([("email", user.email.as_str())])
        .await
        .assert_redirect();

    let emails = mail.queued::<PasswordResetLink>();
    let token = token_in(&emails[0].mailable().url);

    app.post("/reset-password")
        .form([
            ("token", token.as_str()),
            ("email", user.email.as_str()),
            ("password", "password-baru-123"),
            ("password_confirmation", "password-baru-123"),
        ])
        .await
        .assert_redirect_to("/login");

    mail.assert_queued_where::<SecurityNotice>(|email| email.has_to(&user.email));

    app.post("/login")
        .form([("email", user.email.as_str()), ("password", "password-baru-123")])
        .await
        .assert_authenticated_as(&user);

    Ok(())
}

#[laravel::test]
async fn users_can_update_their_name(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.put("/account")
        .acting_as(&user)
        .form([("name", "Nama Baru")])
        .await
        .assert_redirect();

    assert_eq!(User::find_or_fail(user.id).await?.name, "Nama Baru");

    Ok(())
}

#[laravel::test]
async fn changing_the_password_requires_the_current_one(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.put("/account/password")
        .acting_as(&user)
        .form([
            ("current_password", "salah-total"),
            ("password", "password-baru-123"),
            ("password_confirmation", "password-baru-123"),
        ])
        .from("/account")
        .await
        .assert_redirect_back_with_errors(&["current_password"]);

    Ok(())
}

#[laravel::test]
async fn a_changed_password_is_announced_by_email(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory().create().await?;

    app.put("/account/password")
        .acting_as(&user)
        .form([
            ("current_password", "password"),
            ("password", "password-baru-123"),
            ("password_confirmation", "password-baru-123"),
        ])
        .await
        .assert_redirect();

    mail.assert_queued_where::<SecurityNotice>(|email| email.has_to(&user.email));

    Ok(())
}

#[laravel::test]
async fn users_can_log_out(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post("/logout")
        .acting_as(&user)
        .await
        .assert_redirect_to("/login")
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn the_remember_me_checkbox_works_when_sent_as_json(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post("/login")
        .header("x-inertia", "true")
        .json(json!({ "email": user.email, "password": "password", "remember": "on" }))
        .await
        .assert_redirect_to("/tenants")
        .assert_authenticated_as(&user);

    Ok(())
}
