use app::actions::{oauth, tenants};
use app::jobs::{Notice, NotifyApplication};
use app::mail::{EmailChangeLink, SecurityNotice};
use app::models::{AuditEvent, Membership, Role, Tenant, TenantStatus, User};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::{mail, queue};

const CALLBACK: &str = "http://localhost:4001/callback";

async fn person() -> laravel::Result<User> {
    let user = User::factory().create().await?;

    User::find_or_fail(user.id).await
}

/// `acting_as` hands the handler the very object given to it, so anything an earlier request
/// stored has to be read again first.
async fn fresh(user: &User) -> laravel::Result<User> {
    User::find_or_fail(user.id).await
}

/// Signs the user in to an application that wants to hear about their account.
async fn connect(user: &User) -> laravel::Result<()> {
    let (client, _) = oauth::register_client("HRMS", &[CALLBACK.to_owned()], None, true).await?;
    let client = oauth::set_notification_uris(client, None, Some("http://localhost:4001/events")).await?;
    oauth::issue_tokens(client.id, user.id).await?;

    Ok(())
}

async fn ask_for(app: &Application, user: &User, email: &str, password: &str) -> TestResponse {
    app.post("/account/email")
        .acting_as(user)
        .from("/account")
        .form([("email", email), ("current_password", password)])
        .await
}

#[laravel::test]
async fn a_new_email_has_to_be_confirmed_from_its_inbox(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = person().await?;

    ask_for(&app, &user, "Baru@Example.com", "password")
        .await
        .assert_redirect_to("/account");

    assert_eq!(User::find_or_fail(user.id).await?.email, user.email);
    mail.assert_queued_where::<EmailChangeLink>(|email| email.has_to("baru@example.com"));
    mail.assert_queued_where::<SecurityNotice>(|email| email.has_to(&user.email));
    app.get("/account")
        .acting_as(&fresh(&user).await?)
        .await
        .assert_inertia()
        .equals("pendingEmail", "baru@example.com");

    Ok(())
}

#[laravel::test]
async fn opening_the_link_changes_the_email_once(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = person().await?;
    tenants::create(&user, "PT Maju Jaya", "maju-jaya").await?;
    connect(&user).await?;
    ask_for(&app, &user, "baru@example.com", "password")
        .await
        .assert_redirect();
    let url = mail.queued::<EmailChangeLink>()[0].mailable().url.clone();
    let queue = queue::fake();

    app.get(&url)
        .acting_as(&fresh(&user).await?)
        .await
        .assert_redirect_to("/account");

    let changed = User::find_or_fail(user.id).await?;
    assert_eq!(changed.email, "baru@example.com");
    assert!(changed.email_verified_at.is_some());
    let membership = Membership::first_where(Membership::user_id.eq(Some(user.id)))
        .await?
        .unwrap();
    assert_eq!(membership.email, "baru@example.com");
    queue.assert_pushed_where::<NotifyApplication>(|job| {
        job.notice
            == Notice::Updated {
                changed: vec!["email".to_owned()],
            }
    });

    app.get(&url).acting_as(&changed).await.assert_not_found();

    Ok(())
}

#[laravel::test]
async fn an_email_someone_else_uses_looks_the_same(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = person().await?;
    let other = person().await?;

    ask_for(&app, &user, &other.email, "password")
        .await
        .assert_redirect_to("/account")
        .assert_session_missing("errors");

    assert!(mail.queued::<EmailChangeLink>().is_empty());
    mail.assert_queued_where::<SecurityNotice>(|email| email.has_to(&other.email));

    Ok(())
}

#[laravel::test]
async fn changing_the_email_needs_the_password(app: Application) -> laravel::Result<()> {
    let user = person().await?;
    ask_for(&app, &user, "baru@example.com", "salah-total")
        .await
        .assert_redirect_back_with_errors(&["current_password"]);

    let without = User::factory().create().await?;
    let mut without = User::find_or_fail(without.id).await?;
    laravel::model::update!(without { password: None }).await?;
    ask_for(&app, &without, "baru@example.com", "apa-saja")
        .await
        .assert_redirect_back_with_errors(&["current_password"]);

    Ok(())
}

#[laravel::test]
async fn an_old_or_withdrawn_request_changes_nothing(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = person().await?;
    let link = || mail.queued::<EmailChangeLink>().last().unwrap().mailable().url.clone();

    ask_for(&app, &user, "baru@example.com", "password")
        .await
        .assert_redirect();
    app.travel(61.minutes());
    app.get(link()).acting_as(&fresh(&user).await?).await.assert_not_found();

    ask_for(&app, &user, "baru@example.com", "password")
        .await
        .assert_redirect();
    app.delete("/account/email").acting_as(&user).await.assert_redirect();
    app.get(link()).acting_as(&fresh(&user).await?).await.assert_not_found();

    // A new password is how someone who got the warning shuts the door.
    app.travel(2.minutes());
    ask_for(&app, &user, "baru@example.com", "password")
        .await
        .assert_redirect();
    app.put("/account/password")
        .acting_as(&user)
        .form([
            ("current_password", "password"),
            ("password", "password-baru-123"),
            ("password_confirmation", "password-baru-123"),
        ])
        .await
        .assert_redirect();
    app.get(link()).acting_as(&fresh(&user).await?).await.assert_not_found();

    assert_eq!(User::find_or_fail(user.id).await?.email, user.email);

    Ok(())
}

async fn delete_account(app: &Application, user: &User, password: &str) -> TestResponse {
    app.delete("/account")
        .acting_as(user)
        .from("/account")
        .form([("current_password", password)])
        .await
}

#[laravel::test]
async fn deleting_an_account_needs_the_password(app: Application) -> laravel::Result<()> {
    let user = person().await?;

    delete_account(&app, &user, "salah-total")
        .await
        .assert_redirect_back_with_errors(&["current_password"]);

    app.assert_database_has("users", json!({ "id": user.id })).await;

    Ok(())
}

#[laravel::test]
async fn a_deleted_account_leaves_no_trace_of_the_person(app: Application) -> laravel::Result<()> {
    let user = person().await?;
    connect(&user).await?;
    app.post("/login")
        .form([("email", user.email.as_str()), ("password", "salah-total")])
        .await
        .assert_redirect();
    let mail = mail::fake();
    let queue = queue::fake();

    delete_account(&app, &user, "password")
        .await
        .assert_redirect_to("/login")
        .assert_guest();

    app.assert_database_missing("users", json!({ "id": user.id })).await;
    app.assert_database_count("oauth_tokens", 0).await;
    app.assert_database_count("oauth_connections", 0).await;
    app.assert_database_missing("audit_events", json!({ "user_id": user.id }))
        .await;
    app.assert_database_missing("audit_events", json!({ "target": user.email }))
        .await;
    app.assert_database_has("audit_events", json!({ "action": "account_deleted" }))
        .await;
    mail.assert_queued_where::<SecurityNotice>(|email| email.has_to(&user.email));
    queue.assert_pushed_where::<NotifyApplication>(|job| {
        job.notice == Notice::Deleted && job.subject == user.public_id.to_string()
    });

    Ok(())
}

#[laravel::test]
async fn the_only_owner_of_a_shared_tenant_has_to_hand_it_over_first(app: Application) -> laravel::Result<()> {
    let owner = person().await?;
    let colleague = person().await?;
    let tenant = tenants::create(&owner, "PT Maju Jaya", "maju-jaya").await?;
    let invitation = tenants::invite(&tenant, &colleague.email, Role::Member).await?;
    tenants::accept(invitation, &colleague).await?;

    app.get("/account")
        .acting_as(&owner)
        .await
        .assert_inertia()
        .equals("deletion.blockedBy", json!(["PT Maju Jaya"]));
    delete_account(&app, &owner, "password")
        .await
        .assert_redirect_back_with_errors(&["account"]);

    app.assert_database_has("users", json!({ "id": owner.id })).await;

    // With a second owner there is nothing left to hand over.
    let membership = Membership::first_where(Membership::user_id.eq(Some(colleague.id)))
        .await?
        .unwrap();
    tenants::change_role(&tenant, membership, Role::Owner).await?;
    delete_account(&app, &owner, "password")
        .await
        .assert_redirect_to("/login");
    assert_ne!(Tenant::find_or_fail(tenant.id).await?.status, TenantStatus::Suspended);

    Ok(())
}

#[laravel::test]
async fn a_tenant_nobody_else_belongs_to_is_closed_not_destroyed(app: Application) -> laravel::Result<()> {
    let owner = person().await?;
    let tenant = tenants::create(&owner, "PT Sendiri", "sendiri").await?;

    app.get("/account")
        .acting_as(&owner)
        .await
        .assert_inertia()
        .equals("deletion.closing", json!(["PT Sendiri"]));
    delete_account(&app, &owner, "password")
        .await
        .assert_redirect_to("/login");

    assert_eq!(Tenant::find_or_fail(tenant.id).await?.status, TenantStatus::Suspended);
    assert_eq!(
        AuditEvent::query()
            .filter(AuditEvent::tenant_id.eq(Some(tenant.id)) & AuditEvent::action.eq("member_account_deleted"))
            .count()
            .await?,
        1
    );

    Ok(())
}
