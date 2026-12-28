use app::actions::{oauth, tenants, two_factor};
use app::mail::{PasswordResetLink, SecurityNotice};
use app::models::{Role, User};
use app::support::totp;
use laravel::auth::social::{self, Provider};
use laravel::mail;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::Value;

const SECRET: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";

fn code_in(steps: i64) -> String {
    let step = laravel::now().timestamp().as_second() / totp::PERIOD;

    totp::code_at(SECRET, step + steps).expect("a valid secret")
}

fn current_code() -> String {
    code_in(0)
}

fn wrong_code() -> String {
    code_in(100)
}

async fn protected_user() -> laravel::Result<User> {
    let user = User::factory().with_two_factor(SECRET).create().await?;

    User::find_or_fail(user.id).await
}

const CALLBACK: &str = "http://localhost:4001/callback";

/// A complete request from a registered application to sign this person in.
async fn authorize_url() -> laravel::Result<String> {
    let (client, _) = oauth::register_client("HRMS", &[CALLBACK.to_owned()], None, true).await?;

    Ok(format!(
        "/oauth/authorize?response_type=code&client_id={}&redirect_uri={CALLBACK}&state=s&code_challenge={}&code_challenge_method=S256",
        client.client_id,
        "a".repeat(43)
    ))
}

/// Gets the password right, which is where the code is asked for.
async fn password_step(app: &Application, user: &User) -> TestResponse {
    let session = app
        .post("/login")
        .form([("email", user.email.as_str()), ("password", "password")])
        .await;
    session.assert_redirect_to("/login/code").assert_guest();

    session
}

async fn enter(app: &Application, session: &TestResponse, code: &str) -> TestResponse {
    app.post("/login/code")
        .with_cookies_from(session)
        .form([("code", code)])
        .from("/login/code")
        .await
}

#[laravel::test]
async fn the_password_alone_does_not_sign_in(app: Application) -> laravel::Result<()> {
    let user = protected_user().await?;

    let session = password_step(&app, &user).await;

    app.get("/login/code")
        .with_cookies_from(&session)
        .await
        .assert_inertia()
        .component("auth/TwoFactorChallenge");
    for closed in ["/account", "/tenants", &authorize_url().await?] {
        app.get(closed)
            .with_cookies_from(&session)
            .await
            .assert_redirect_to("/login");
    }
    app.assert_database_count("oauth_codes", 0).await;

    Ok(())
}

#[laravel::test]
async fn the_right_code_finishes_signing_in(app: Application) -> laravel::Result<()> {
    let user = protected_user().await?;
    let session = password_step(&app, &user).await;

    enter(&app, &session, &current_code())
        .await
        .assert_redirect_to("/tenants")
        .assert_authenticated_as(&user);

    app.assert_database_has("audit_events", json!({ "action": "login", "user_id": user.id }))
        .await;

    Ok(())
}

#[laravel::test]
async fn a_code_may_be_typed_with_spaces(app: Application) -> laravel::Result<()> {
    app.freeze_time();
    let user = protected_user().await?;
    let session = password_step(&app, &user).await;
    let code = current_code();

    enter(&app, &session, &format!(" {} {} ", &code[..3], &code[3..]))
        .await
        .assert_authenticated_as(&user);

    Ok(())
}

#[laravel::test]
async fn a_wrong_code_stays_signed_out_and_is_recorded(app: Application) -> laravel::Result<()> {
    let user = protected_user().await?;
    let session = password_step(&app, &user).await;

    enter(&app, &session, &wrong_code())
        .await
        .assert_redirect_back_with_errors(&["code"])
        .assert_guest();

    app.assert_database_has("audit_events", json!({ "action": "mfa_failed", "user_id": user.id }))
        .await;

    Ok(())
}

#[laravel::test]
async fn a_code_works_only_once(app: Application) -> laravel::Result<()> {
    app.freeze_time();
    let user = protected_user().await?;
    let code = current_code();
    let first = password_step(&app, &user).await;
    enter(&app, &first, &code).await.assert_authenticated_as(&user);

    let second = password_step(&app, &user).await;

    enter(&app, &second, &code).await.assert_guest();

    Ok(())
}

#[laravel::test]
async fn remember_me_and_the_intended_page_survive_the_code_step(app: Application) -> laravel::Result<()> {
    let user = protected_user().await?;
    let url = authorize_url().await?;
    let visitor = app.get(&url).await;
    visitor.assert_redirect_to("/login");
    let session = app
        .post("/login")
        .with_cookies_from(&visitor)
        .form([
            ("email", user.email.as_str()),
            ("password", "password"),
            ("remember", "on"),
        ])
        .await;

    let done = enter(&app, &session, &current_code()).await;

    let location = done.header("location").expect("a redirect").to_owned();
    assert!(location.ends_with(&url), "{location}");
    let remembered = User::find_or_fail(user.id).await?;
    assert!(remembered.remember_token.is_some());

    Ok(())
}

#[laravel::test]
async fn an_old_pending_sign_in_starts_over(app: Application) -> laravel::Result<()> {
    let user = protected_user().await?;
    let session = password_step(&app, &user).await;

    app.travel(11.minutes());

    enter(&app, &session, &current_code())
        .await
        .assert_redirect_to("/login")
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn an_account_suspended_before_the_code_is_refused(app: Application) -> laravel::Result<()> {
    let user = protected_user().await?;
    let session = password_step(&app, &user).await;

    app::actions::accounts::suspend(user).await?;

    enter(&app, &session, &current_code())
        .await
        .assert_redirect_to("/login")
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn the_code_page_needs_a_password_step_first(app: Application) {
    app.get("/login/code").await.assert_redirect_to("/login");
    app.post("/login/code")
        .form([("code", "123456")])
        .await
        .assert_redirect_to("/login")
        .assert_guest();
}

#[laravel::test]
async fn signing_in_through_a_provider_asks_for_the_code_too(app: Application) -> laravel::Result<()> {
    let user = protected_user().await?;
    let _social = social::fake().with(
        Provider::GOOGLE,
        social::User::fake("g-1").name("Sari").verified_email(&user.email),
    );

    app.get("/auth/google/callback")
        .await
        .assert_redirect_to("/login/code")
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn guessing_is_capped_per_minute_from_any_address(app: Application) -> laravel::Result<()> {
    app.freeze_time();
    let user = protected_user().await?;
    let session = password_step(&app, &user).await;

    for _ in 0..5 {
        enter(&app, &session, &wrong_code()).await.assert_redirect();
    }

    app.post("/login/code")
        .with_ip([203, 0, 113, 7])
        .with_cookies_from(&session)
        .form([("code", current_code().as_str())])
        .await
        .assert_too_many_requests();

    Ok(())
}

#[laravel::test]
async fn guessing_is_capped_per_hour_and_the_owner_is_warned_once(app: Application) -> laravel::Result<()> {
    app.freeze_time();
    let mail = mail::fake();
    let user = protected_user().await?;

    for _ in 0..4 {
        let session = password_step(&app, &user).await;
        for _ in 0..5 {
            enter(&app, &session, &wrong_code()).await.assert_redirect();
        }
        app.travel(61.seconds());
    }

    // The hour has given back one try by now, and no more.
    let session = password_step(&app, &user).await;
    enter(&app, &session, &wrong_code()).await.assert_redirect();
    enter(&app, &session, &current_code()).await.assert_too_many_requests();

    assert_eq!(mail.queued::<SecurityNotice>().len(), 1);

    Ok(())
}

#[laravel::test]
async fn guesses_sent_all_at_once_are_capped_too(_app: Application) -> laravel::Result<()> {
    let user = protected_user().await?;
    // A guess shaped like a recovery code waits on the database, so the others overtake it.
    let guess = || two_factor::check(&user, "bukan-kodenya", None);

    let (a, b, c, d, e, f, g, h) = tokio::join!(guess(), guess(), guess(), guess(), guess(), guess(), guess(), guess());

    let checked = [a, b, c, d, e, f, g, h]
        .iter()
        .filter(|outcome| outcome.is_ok())
        .count();
    assert_eq!(checked, 5);

    Ok(())
}

#[laravel::test]
async fn resetting_the_password_keeps_two_factor_on(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = protected_user().await?;
    app.post("/forgot-password")
        .form([("email", user.email.as_str())])
        .await;
    let emails = mail.queued::<PasswordResetLink>();
    let token = emails[0]
        .mailable()
        .url
        .split("/reset-password/")
        .nth(1)
        .and_then(|rest| rest.split('?').next())
        .expect("the link carries the token")
        .to_owned();

    app.post("/reset-password")
        .form([
            ("token", token.as_str()),
            ("email", user.email.as_str()),
            ("password", "password-baru-123"),
            ("password_confirmation", "password-baru-123"),
        ])
        .await
        .assert_redirect_to("/login");

    app.post("/login")
        .form([("email", user.email.as_str()), ("password", "password-baru-123")])
        .await
        .assert_redirect_to("/login/code")
        .assert_guest();

    Ok(())
}

async fn fresh(user: &User) -> laravel::Result<User> {
    User::find_or_fail(user.id).await
}

async fn plain_user() -> laravel::Result<User> {
    let user = User::factory().create().await?;

    fresh(&user).await
}

/// Starts setup and returns a code the authenticator would show for the new secret.
async fn start_setup(app: &Application, user: &User) -> laravel::Result<String> {
    app.post("/account/two-factor").acting_as(user).await.assert_redirect();
    let secret = fresh(user).await?.two_factor_secret.expect("setup stores a secret");
    let step = laravel::now().timestamp().as_second() / totp::PERIOD;

    Ok(totp::code_at(&secret, step).expect("a valid secret"))
}

/// `acting_as` hands the handler the record as given, so it is loaded again after setup started.
async fn confirm_setup(app: &Application, user: &User, code: &str, password: &str) -> laravel::Result<TestResponse> {
    let user = fresh(user).await?;

    Ok(app
        .post("/account/two-factor/confirmation")
        .acting_as(&user)
        .form([("code", code), ("current_password", password)])
        .from("/account")
        .await)
}

/// A user with two-factor on, and the recovery codes they were shown.
async fn enrolled() -> laravel::Result<(User, Vec<String>)> {
    let mut user = plain_user().await?;
    two_factor::begin_setup(&mut user).await?;
    let secret = fresh(&user).await?.two_factor_secret.expect("setup stores a secret");
    let step = laravel::now().timestamp().as_second() / totp::PERIOD;
    let code = totp::code_at(&secret, step).expect("a valid secret");
    let codes = two_factor::confirm(&mut user, &code).await?.expect("the right code");

    Ok((fresh(&user).await?, codes))
}

#[laravel::test]
async fn starting_setup_shows_the_secret_but_protects_nothing_yet(app: Application) -> laravel::Result<()> {
    let user = plain_user().await?;

    start_setup(&app, &user).await?;

    let secret = fresh(&user).await?.two_factor_secret.expect("a secret").to_string();
    app.get("/account")
        .acting_as(&fresh(&user).await?)
        .await
        .assert_inertia()
        .equals("twoFactor.enabled", false)
        .equals("twoFactor.setup.secret", secret);
    app.post("/login")
        .form([("email", user.email.as_str()), ("password", "password")])
        .await
        .assert_authenticated_as(&user);

    Ok(())
}

#[laravel::test]
async fn unverified_accounts_cannot_set_it_up(app: Application) -> laravel::Result<()> {
    let user = User::factory().unverified().create().await?;

    app.post("/account/two-factor")
        .acting_as(&user)
        .await
        .assert_redirect_to("/verify-email");

    assert!(fresh(&user).await?.two_factor_secret.is_none());

    Ok(())
}

#[laravel::test]
async fn a_wrong_code_or_password_turns_nothing_on(app: Application) -> laravel::Result<()> {
    app.freeze_time();
    let user = plain_user().await?;
    let code = start_setup(&app, &user).await?;
    let wrong = if code == "000000" { "000001" } else { "000000" };

    confirm_setup(&app, &user, wrong, "password")
        .await?
        .assert_redirect_back_with_errors(&["code"]);
    confirm_setup(&app, &user, &code, "salah-total")
        .await?
        .assert_redirect_back_with_errors(&["current_password"]);

    assert!(!fresh(&user).await?.has_two_factor());

    Ok(())
}

#[laravel::test]
async fn confirming_turns_it_on_and_shows_eight_recovery_codes_once(app: Application) -> laravel::Result<()> {
    app.freeze_time();
    let mail = mail::fake();
    let user = plain_user().await?;
    let (client, _) =
        oauth::register_client("HRMS", &["http://localhost:4001/callback".to_owned()], None, true).await?;
    let tokens = oauth::issue_tokens(client.id, user.id).await?;
    let code = start_setup(&app, &user).await?;

    let confirmed = confirm_setup(&app, &user, &code, "password").await?;

    let user_now = fresh(&user).await?;
    assert!(user_now.has_two_factor());
    assert_ne!(user_now.password, user.password, "other devices are signed out");
    app.get("/account")
        .acting_as(&user_now)
        .with_cookies_from(&confirmed)
        .await
        .assert_inertia()
        .equals("twoFactor.enabled", true)
        .equals("twoFactor.setup", Value::Null)
        .equals("twoFactor.recoveryCodesLeft", 8)
        .has_count("twoFactor.recoveryCodes", 8);
    app.get("/account")
        .acting_as(&user_now)
        .await
        .assert_inertia()
        .equals("twoFactor.recoveryCodes", Value::Null);
    app.get("/api/oauth/userinfo")
        .token(&tokens.access_token)
        .await
        .assert_unauthorized();
    app.assert_database_has("audit_events", json!({ "action": "mfa_enabled", "user_id": user.id }))
        .await;
    mail.assert_queued_where::<SecurityNotice>(|notice| notice.has_to(&user.email));

    // The code that confirmed setup is spent.
    let session = password_step(&app, &user_now).await;
    enter(&app, &session, &code).await.assert_guest();

    Ok(())
}

#[laravel::test]
async fn an_account_without_a_password_confirms_with_the_code_alone(app: Application) -> laravel::Result<()> {
    app.freeze_time();
    let user = plain_user().await?;
    let mut user = fresh(&user).await?;
    laravel::model::update!(user { password: None }).await?;
    let code = start_setup(&app, &user).await?;

    app.post("/account/two-factor/confirmation")
        .acting_as(&fresh(&user).await?)
        .form([("code", code.as_str())])
        .await
        .assert_redirect();

    assert!(fresh(&user).await?.has_two_factor());

    Ok(())
}

#[laravel::test]
async fn starting_again_cannot_replace_a_working_secret(app: Application) -> laravel::Result<()> {
    let (user, _) = enrolled().await?;
    let secret = user.two_factor_secret.as_ref().expect("a secret").to_string();

    app.post("/account/two-factor").acting_as(&user).await.assert_redirect();

    let user = fresh(&user).await?;
    assert!(user.has_two_factor());
    assert_eq!(user.two_factor_secret.expect("a secret").to_string(), secret);

    Ok(())
}

#[laravel::test]
async fn a_recovery_code_signs_in_once_however_it_is_typed(app: Application) -> laravel::Result<()> {
    let (user, codes) = enrolled().await?;
    let typed = codes[0].replace('-', "").to_uppercase();

    let first = password_step(&app, &user).await;
    enter(&app, &first, &typed).await.assert_authenticated_as(&user);
    let second = password_step(&app, &user).await;
    enter(&app, &second, &codes[0]).await.assert_guest();

    app.assert_database_has(
        "audit_events",
        json!({ "action": "mfa_recovery_used", "user_id": user.id }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn a_pending_setup_can_be_dropped(app: Application) -> laravel::Result<()> {
    let user = plain_user().await?;
    start_setup(&app, &user).await?;

    app.delete("/account/two-factor")
        .acting_as(&fresh(&user).await?)
        .await
        .assert_redirect();

    assert!(fresh(&user).await?.two_factor_secret.is_none());

    Ok(())
}

#[laravel::test]
async fn turning_it_off_needs_a_code(app: Application) -> laravel::Result<()> {
    let (user, codes) = enrolled().await?;

    app.delete("/account/two-factor")
        .acting_as(&user)
        .from("/account")
        .await
        .assert_redirect_back_with_errors(&["code"]);
    app.delete("/account/two-factor")
        .acting_as(&user)
        .form([("code", "kode-salah")])
        .from("/account")
        .await
        .assert_redirect_back_with_errors(&["code"]);
    assert!(fresh(&user).await?.has_two_factor());

    app.delete("/account/two-factor")
        .acting_as(&user)
        .form([("code", codes[0].as_str())])
        .from("/account")
        .await
        .assert_redirect_back_without_errors();

    let user = fresh(&user).await?;
    assert!(!user.has_two_factor() && user.two_factor_secret.is_none());
    app.assert_database_has("audit_events", json!({ "action": "mfa_disabled", "user_id": user.id }))
        .await;

    Ok(())
}

#[laravel::test]
async fn new_recovery_codes_replace_the_old_ones(app: Application) -> laravel::Result<()> {
    let (user, codes) = enrolled().await?;

    app.post("/account/two-factor/recovery-codes")
        .acting_as(&user)
        .form([("code", codes[0].as_str())])
        .await
        .assert_redirect()
        .assert_session_where("recovery_codes", |fresh_codes: Vec<String>| {
            fresh_codes.len() == 8 && !fresh_codes.contains(&codes[1])
        });

    let session = password_step(&app, &user).await;
    enter(&app, &session, &codes[1]).await.assert_guest();

    Ok(())
}

fn requiring() -> Application {
    app::testing::configure()
        .with_env("MFA_REQUIRED_FOR_ADMINS", "true")
        .create()
}

/// A tenant named "maju-jaya" with the user in it under the given role.
async fn member_as(user: &User, role: Role) -> laravel::Result<()> {
    let owner = plain_user().await?;
    let tenant = tenants::create(&owner, "PT Maju Jaya", "maju-jaya").await?;
    let invitation = tenants::invite(&tenant, &user.email, role).await?;
    tenants::accept(invitation, user).await?;

    Ok(())
}

#[laravel::test(app = requiring)]
async fn owners_and_admins_must_set_it_up_before_using_the_console(app: Application) -> laravel::Result<()> {
    for (role, slug) in [(Role::Owner, "satu"), (Role::Admin, "dua")] {
        let owner = plain_user().await?;
        let tenant = tenants::create(&owner, "PT Uji", slug).await?;
        let user = if role == Role::Owner {
            owner
        } else {
            let user = plain_user().await?;
            let invitation = tenants::invite(&tenant, &user.email, role).await?;
            tenants::accept(invitation, &user).await?;
            user
        };

        for page in ["", "/members", "/billing"] {
            app.get(format!("/t/{slug}{page}"))
                .acting_as(&user)
                .await
                .assert_redirect_to("/account");
        }
        app.get("/account")
            .acting_as(&user)
            .await
            .assert_inertia()
            .equals("twoFactor.required", true);
    }

    Ok(())
}

#[laravel::test(app = requiring)]
async fn members_and_protected_admins_are_let_through(app: Application) -> laravel::Result<()> {
    let member = plain_user().await?;
    member_as(&member, Role::Member).await?;
    let admin = protected_user().await?;
    let tenant = tenants::create(&admin, "PT Lain", "lain").await?;

    app.get("/t/maju-jaya").acting_as(&member).await.assert_ok();
    app.get(format!("/t/{}", tenant.slug))
        .acting_as(&admin)
        .await
        .assert_ok();
    app.get("/account")
        .acting_as(&member)
        .await
        .assert_inertia()
        .equals("twoFactor.required", false);

    Ok(())
}

#[laravel::test(app = requiring)]
async fn admins_who_owe_it_cannot_reach_other_applications_either(app: Application) -> laravel::Result<()> {
    let (client, _) = oauth::register_client("HRMS", &[CALLBACK.to_owned()], None, true).await?;
    let admin = plain_user().await?;
    member_as(&admin, Role::Admin).await?;

    app.get(format!(
        "/oauth/authorize?response_type=code&client_id={}&redirect_uri={CALLBACK}&state=s&code_challenge={}&code_challenge_method=S256",
        client.client_id,
        "a".repeat(43)
    ))
    .acting_as(&admin)
    .await
    .assert_redirect_to("/account");
    app.assert_database_count("oauth_codes", 0).await;

    // Tokens handed out before the switch was turned on stop renewing.
    assert!(!oauth::may_receive_tokens(&client, admin.id).await?);

    Ok(())
}

#[laravel::test]
async fn nothing_is_required_while_the_switch_is_off(app: Application) -> laravel::Result<()> {
    let owner = plain_user().await?;
    tenants::create(&owner, "PT Maju Jaya", "maju-jaya").await?;

    app.get("/t/maju-jaya").acting_as(&owner).await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn the_operator_can_reset_a_lost_authenticator(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let (user, _) = enrolled().await?;
    let (client, _) =
        oauth::register_client("HRMS", &["http://localhost:4001/callback".to_owned()], None, true).await?;
    let tokens = oauth::issue_tokens(client.id, user.id).await?;

    two_factor::reset(fresh(&user).await?).await?;

    app.post("/login")
        .form([("email", user.email.as_str()), ("password", "password")])
        .await
        .assert_authenticated_as(&user);
    app.get("/api/oauth/userinfo")
        .token(&tokens.access_token)
        .await
        .assert_unauthorized();
    app.assert_database_has("audit_events", json!({ "action": "mfa_reset", "user_id": user.id }))
        .await;
    mail.assert_queued_where::<SecurityNotice>(|notice| notice.has_to(&user.email));

    Ok(())
}
