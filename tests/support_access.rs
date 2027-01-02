//! Who may open support access: a role given only from the terminal, with the second step on.

use app::http::middleware::ensure_support_role;
use app::mail::SecurityNotice;
use app::models::{SupportRole, User};
use laravel::Application;
use laravel::auth::{Authenticate, RequireVerifiedEmail};
use laravel::mail;
use laravel::testing::prelude::*;

const SECRET: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";

async fn reached() -> &'static str {
    "terbuka"
}

/// The application with one page for each role, which is all the middleware guards for now.
fn app_with_pages() -> Application {
    app::testing::configure()
        .with_routing(|routing, _| {
            routing.web(|route| {
                route
                    .middleware(Authenticate)
                    .middleware(RequireVerifiedEmail)
                    .group(|route| {
                        route
                            .get("/support-test/operator", reached)
                            .middleware(ensure_support_role(SupportRole::Operator));
                        route
                            .get("/support-test/approver", reached)
                            .middleware(ensure_support_role(SupportRole::Approver));
                        route
                            .get("/support-test/admin", reached)
                            .middleware(ensure_support_role(SupportRole::Admin));
                    });
            });
        })
        .create()
}

async fn with_role(role: SupportRole) -> laravel::Result<User> {
    let user = User::factory().with_two_factor(SECRET).support(role).create().await?;

    User::find_or_fail(user.id).await
}

#[laravel::test]
async fn grant_sets_the_role_and_is_audited(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory().create().await?;

    app.command(&format!("support:grant {} operator", user.email))
        .await
        .assert_successful();

    assert_eq!(
        User::find_or_fail(user.id).await?.support_role,
        Some(SupportRole::Operator)
    );
    app.assert_database_has(
        "audit_events",
        json!({ "action": "support_role_granted", "user_id": user.id, "target": "operator" }),
    )
    .await;
    mail.assert_queued_where::<SecurityNotice>(|notice| notice.has_to(&user.email));

    // Granting again changes the role, and the change is on record too.
    app.command(&format!("support:grant {} admin", user.email.to_uppercase()))
        .await
        .assert_successful();

    assert_eq!(
        User::find_or_fail(user.id).await?.support_role,
        Some(SupportRole::Admin)
    );
    app.assert_database_has(
        "audit_events",
        json!({ "action": "support_role_granted", "user_id": user.id, "target": "admin" }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn grant_refuses_what_it_cannot_make_sense_of(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let unverified = User::factory().unverified().create().await?;

    for command in [
        format!("support:grant {} dewa", user.email),
        format!("support:grant {} superadmin", user.email),
        format!("support:grant {} operator", unverified.email),
        "support:grant tidak-ada@example.com operator".to_owned(),
    ] {
        app.command(&command).await.assert_failed();
    }

    assert_eq!(User::find_or_fail(user.id).await?.support_role, None);
    assert_eq!(User::find_or_fail(unverified.id).await?.support_role, None);
    app.assert_database_count("audit_events", 0).await;

    Ok(())
}

#[laravel::test]
async fn revoke_takes_the_role_away_and_is_audited(app: Application) -> laravel::Result<()> {
    let user = with_role(SupportRole::Approver).await?;

    app.command(&format!("support:revoke {}", user.email))
        .await
        .assert_successful();

    assert_eq!(User::find_or_fail(user.id).await?.support_role, None);
    app.assert_database_has(
        "audit_events",
        json!({ "action": "support_role_revoked", "user_id": user.id, "target": "approver" }),
    )
    .await;

    // Nothing to take away, nothing to record.
    app.command(&format!("support:revoke {}", user.email))
        .await
        .assert_successful();
    app.assert_database_count("audit_events", 1).await;
    app.command("support:revoke tidak-ada@example.com")
        .await
        .assert_failed();

    Ok(())
}

#[laravel::test(app = app_with_pages)]
async fn a_support_user_without_two_factor_is_refused(app: Application) -> laravel::Result<()> {
    let user = User::factory().support(SupportRole::Admin).create().await?;
    assert!(!user.has_two_factor());

    for page in ["operator", "approver", "admin"] {
        app.get(format!("/support-test/{page}"))
            .acting_as(&user)
            .await
            .assert_redirect_to("/account");
    }

    Ok(())
}

#[laravel::test(app = app_with_pages)]
async fn a_superadmin_is_not_a_support_operator_by_that_alone(app: Application) -> laravel::Result<()> {
    let superadmin = User::factory().with_two_factor(SECRET).superadmin().create().await?;
    let owner = User::factory().with_two_factor(SECRET).create().await?;

    for user in [&superadmin, &owner] {
        for page in ["operator", "approver", "admin"] {
            app.get(format!("/support-test/{page}"))
                .acting_as(user)
                .await
                .assert_not_found();
        }
    }

    Ok(())
}

#[laravel::test(app = app_with_pages)]
async fn an_operator_cannot_reach_an_admin_route(app: Application) -> laravel::Result<()> {
    let operator = with_role(SupportRole::Operator).await?;

    app.get("/support-test/operator").acting_as(&operator).await.assert_ok();
    app.get("/support-test/approver")
        .acting_as(&operator)
        .await
        .assert_forbidden();
    app.get("/support-test/admin")
        .acting_as(&operator)
        .await
        .assert_forbidden();

    Ok(())
}

#[laravel::test(app = app_with_pages)]
async fn each_role_reaches_its_own_level_and_below(app: Application) -> laravel::Result<()> {
    let approver = with_role(SupportRole::Approver).await?;
    let admin = with_role(SupportRole::Admin).await?;

    app.get("/support-test/operator").acting_as(&approver).await.assert_ok();
    app.get("/support-test/approver").acting_as(&approver).await.assert_ok();
    app.get("/support-test/admin")
        .acting_as(&approver)
        .await
        .assert_forbidden();

    for page in ["operator", "approver", "admin"] {
        app.get(format!("/support-test/{page}"))
            .acting_as(&admin)
            .await
            .assert_ok();
    }

    Ok(())
}

#[laravel::test(app = app_with_pages)]
async fn guests_and_unverified_people_never_get_in(app: Application) -> laravel::Result<()> {
    app.get("/support-test/operator").await.assert_redirect_to("/login");

    let unverified = User::factory()
        .unverified()
        .with_two_factor(SECRET)
        .support(SupportRole::Admin)
        .create()
        .await?;
    app.get("/support-test/operator")
        .acting_as(&unverified)
        .await
        .assert_redirect_to("/verify-email");

    Ok(())
}

#[laravel::test(app = app_with_pages)]
async fn a_suspended_operator_is_turned_away(app: Application) -> laravel::Result<()> {
    let operator = with_role(SupportRole::Operator).await?;
    app.command(&format!("users:suspend {}", operator.email))
        .await
        .assert_successful();

    let operator = User::find_or_fail(operator.id).await?;
    assert!(operator.is_suspended());
    app.get("/support-test/operator")
        .acting_as(&operator)
        .await
        .assert_redirect_to("/login");

    Ok(())
}
