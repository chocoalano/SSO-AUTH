use app::actions::tenants;
use app::models::User;
use app::support::totp;
use laravel::testing::prelude::*;
use serde_json::json;

const SECRET: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";

fn code_in(steps: i64) -> String {
    let step = laravel::now().timestamp().as_second() / totp::PERIOD;

    totp::code_at(SECRET, step + steps).expect("a valid secret")
}

async fn superadmin() -> laravel::Result<User> {
    let user = User::factory().with_two_factor(SECRET).superadmin().create().await?;

    User::find_or_fail(user.id).await
}

async fn someone() -> laravel::Result<User> {
    let user = User::factory().create().await?;

    User::find_or_fail(user.id).await
}

fn suspension_of(user: &User) -> String {
    format!("/superadmin/users/{}/suspension", user.id)
}

#[laravel::test]
async fn guests_are_sent_to_sign_in(app: Application) {
    app.get("/superadmin").await.assert_redirect_to("/login");
}

#[laravel::test]
async fn nobody_else_learns_the_panel_exists_not_even_a_tenant_owner(app: Application) -> laravel::Result<()> {
    let owner = someone().await?;
    tenants::create(&owner, "PT Maju Jaya", "maju-jaya").await?;
    let target = someone().await?;

    for page in [
        "/superadmin".to_owned(),
        "/superadmin/users".to_owned(),
        format!("/superadmin/users/{}", target.id),
        "/superadmin/tenants".to_owned(),
        "/superadmin/tenants/maju-jaya".to_owned(),
        "/superadmin/applications".to_owned(),
        "/superadmin/clients".to_owned(),
        "/superadmin/billing".to_owned(),
        "/superadmin/security".to_owned(),
        "/superadmin/package".to_owned(),
        "/superadmin/panda-licenses".to_owned(),
        "/superadmin/audit".to_owned(),
        "/superadmin/search?q=a".to_owned(),
    ] {
        app.get(&page).acting_as(&owner).await.assert_not_found();
    }
    app.post(suspension_of(&target))
        .acting_as(&owner)
        .form([("reason", "percobaan")])
        .await
        .assert_not_found();
    assert!(!User::find_or_fail(target.id).await?.is_suspended());

    Ok(())
}

#[laravel::test]
async fn a_superadmin_needs_two_step_verification(app: Application) -> laravel::Result<()> {
    let user = User::factory().superadmin().create().await?;
    let user = User::find_or_fail(user.id).await?;

    app.get("/superadmin")
        .acting_as(&user)
        .await
        .assert_redirect_to("/account");

    Ok(())
}

#[laravel::test]
async fn a_change_asks_for_a_code_and_then_trusts_it_for_a_quarter_hour(app: Application) -> laravel::Result<()> {
    let admin = superadmin().await?;
    let first = someone().await?;
    let second = someone().await?;
    let third = someone().await?;

    app.post(suspension_of(&first))
        .acting_as(&admin)
        .json(json!({ "reason": "laporan penyalahgunaan" }))
        .await
        .assert_invalid(&["code"]);
    app.post(suspension_of(&first))
        .acting_as(&admin)
        .json(json!({ "reason": "laporan penyalahgunaan", "code": code_in(100) }))
        .await
        .assert_invalid(&["code"]);
    assert!(!User::find_or_fail(first.id).await?.is_suspended());

    let confirmed = app
        .post(suspension_of(&first))
        .acting_as(&admin)
        .form([("reason", "laporan penyalahgunaan"), ("code", &code_in(0))])
        .await;
    confirmed.assert_redirect();
    assert!(User::find_or_fail(first.id).await?.is_suspended());

    let again = app
        .post(suspension_of(&second))
        .acting_as(&admin)
        .with_cookies_from(&confirmed)
        .form([("reason", "laporan yang sama")])
        .await;
    again.assert_redirect();
    assert!(User::find_or_fail(second.id).await?.is_suspended());

    app.travel(16.minutes());
    app.post(suspension_of(&third))
        .acting_as(&admin)
        .with_cookies_from(&confirmed)
        .json(json!({ "reason": "laporan yang sama" }))
        .await
        .assert_invalid(&["code"]);
    assert!(!User::find_or_fail(third.id).await?.is_suspended());

    Ok(())
}

#[laravel::test]
async fn signing_in_with_a_code_counts_as_proof(app: Application) -> laravel::Result<()> {
    let admin = superadmin().await?;
    let target = someone().await?;

    app.post(suspension_of(&target))
        .acting_as(&admin)
        .with_session(json!({ "auth_time": laravel::now().timestamp().as_second() }))
        .form([("reason", "laporan penyalahgunaan")])
        .await
        .assert_redirect();
    assert!(User::find_or_fail(target.id).await?.is_suspended());

    Ok(())
}

#[laravel::test]
async fn every_change_needs_a_reason_and_is_recorded_with_it(app: Application) -> laravel::Result<()> {
    let admin = superadmin().await?;
    let target = someone().await?;
    let fresh = json!({ "auth_time": laravel::now().timestamp().as_second() });

    app.post(suspension_of(&target))
        .acting_as(&admin)
        .with_session(fresh.clone())
        .json(json!({ "reason": "" }))
        .await
        .assert_invalid(&["reason"]);

    app.post(suspension_of(&target))
        .acting_as(&admin)
        .with_session(fresh)
        .form([("reason", "laporan penyalahgunaan")])
        .await
        .assert_redirect();
    app.assert_database_has(
        "audit_events",
        json!({
            "user_id": admin.id,
            "action": "admin_user_suspended",
            "target": target.email,
            "reason": "laporan penyalahgunaan",
        }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn superadmins_are_made_and_unmade_from_the_terminal(app: Application) -> laravel::Result<()> {
    let user = someone().await?;

    app.command(&format!("admins:grant {}", user.email))
        .await
        .assert_successful();
    assert!(User::find_or_fail(user.id).await?.is_superadmin());
    app.command("admins:list")
        .await
        .assert_successful()
        .assert_output_contains(&user.email);

    app.command(&format!("admins:revoke {}", user.email))
        .await
        .assert_successful();
    assert!(!User::find_or_fail(user.id).await?.is_superadmin());

    app.command("admins:grant tidak-ada@example.com").await.assert_failed();
    let unverified = User::factory().unverified().create().await?;
    app.command(&format!("admins:grant {}", unverified.email))
        .await
        .assert_failed();

    Ok(())
}
