use app::actions::{access, app_grants, oauth, tenants};
use app::mail::EmployeeInvitation;
use app::models::{
    AppAccessGrant, GrantKind, Membership, MembershipStatus, Role, SocialAccount, Tenant, TenantApplication, User,
};
use laravel::hash;
use laravel::mail;
use laravel::model::{create, update};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;

const EMAIL: &str = "budi@example.com";
const PASSWORD: &str = "kata-sandi-baru-123";

async fn tenant_with_hrms() -> laravel::Result<Tenant> {
    let owner = User::factory().create().await?;
    let tenant = tenants::create(&owner, "PT Maju Jaya", "maju-jaya").await?;
    tenants::activate(&tenant, "hrms").await?;
    switch(&tenant, true).await?;

    Ok(tenant)
}

async fn switch(tenant: &Tenant, on: bool) -> laravel::Result<()> {
    update!(TenantApplication::query().filter(
        TenantApplication::tenant_id.eq(tenant.id) & TenantApplication::app_code.eq("HRMS")
    ) {
        manages_access: on
    })
    .await?;

    Ok(())
}

/// Invites `EMAIL` as an employee with HRMS access waiting, and returns the link in the mail.
async fn invite(tenant: &Tenant) -> laravel::Result<(Membership, String)> {
    let (client, _) =
        oauth::register_client("HRMS", &["http://localhost:4001/callback".to_owned()], None, true).await?;
    let client = oauth::link_to_application(client, "hrms", None).await?;
    let membership = tenants::invite(tenant, EMAIL, Role::Employee).await?;
    let mut grant = create!(AppAccessGrant {
        tenant_id: tenant.id,
        membership_id: Some(membership.id),
        email: EMAIL,
        name: "Budi Santoso",
        app_code: "HRMS",
        oauth_client_id: client.id,
        kind: GrantKind::Grant,
    })
    .await?;

    let mail = mail::fake();
    app_grants::send_invitation(tenant, &membership, &mut grant).await?;
    let url = mail.queued::<EmployeeInvitation>()[0].mailable().url.clone();
    assert!(grant.notified_at.is_some());

    Ok((membership, url))
}

fn registration() -> [(&'static str, &'static str); 3] {
    [
        ("name", "Budi Santoso"),
        ("password", PASSWORD),
        ("password_confirmation", PASSWORD),
    ]
}

fn assert_state(response: TestResponse, state: &str) {
    response
        .assert_ok()
        .assert_inertia()
        .component("auth/Activate")
        .equals("state", state);
}

async fn budi() -> laravel::Result<User> {
    Ok(User::first_where(User::email.eq(EMAIL)).await?.expect("an account"))
}

async fn held(tenant: &Tenant, user: &User) -> laravel::Result<Vec<String>> {
    access::permissions(tenant.id, user.id, "HRMS").await
}

#[laravel::test]
async fn a_new_person_sets_a_password_once_and_has_access(app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms().await?;
    let (membership, url) = invite(&tenant).await?;

    app.get(&url)
        .await
        .assert_inertia()
        .component("auth/Activate")
        .equals("state", "register")
        .equals("email", EMAIL)
        .equals("name", "Budi Santoso")
        .equals("tenant", "PT Maju Jaya")
        .equals("application", "HRMS");

    app.post(&url)
        .form(registration())
        .await
        .assert_redirect_to("/account")
        .assert_authenticated();

    let user = budi().await?;
    assert!(user.email_verified_at.is_some());
    assert_eq!(held(&tenant, &user).await?, ["hrms.access"]);
    let membership = Membership::find_or_fail(membership.id).await?;
    assert_eq!(membership.status, MembershipStatus::Active);
    assert_eq!(membership.user_id, Some(user.id));

    Ok(())
}

#[laravel::test]
async fn a_weak_or_unconfirmed_password_is_refused(app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms().await?;
    let (_, url) = invite(&tenant).await?;

    app.post(&url)
        .form([
            ("name", "Budi"),
            ("password", "pendek"),
            ("password_confirmation", "lain"),
        ])
        .from(&url)
        .await
        .assert_redirect_back_with_errors(&["password"]);

    assert!(User::first_where(User::email.eq(EMAIL)).await?.is_none());

    Ok(())
}

#[laravel::test]
async fn an_unverified_account_is_taken_over(app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms().await?;
    // Someone else typed this address in before its owner was invited.
    let squatter = User::factory()
        .unverified()
        .state(|user, _| user.email(EMAIL))
        .create()
        .await?;
    create!(SocialAccount {
        user_id: squatter.id,
        provider: "google",
        provider_user_id: "penyusup",
    })
    .await?;
    let (_, url) = invite(&tenant).await?;

    assert_state(app.get(&url).await, "register");
    app.post(&url).form(registration()).await.assert_redirect_to("/account");

    let user = budi().await?;
    assert_eq!(user.id, squatter.id);
    assert!(user.email_verified_at.is_some());
    assert!(!hash::check("password", user.password.as_ref().expect("a password")).await);
    app.assert_database_count("social_accounts", 0).await;

    Ok(())
}

#[laravel::test]
async fn a_verified_account_must_sign_in_first(app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms().await?;
    let user = User::factory().state(|user, _| user.email(EMAIL)).create().await?;
    let (membership, url) = invite(&tenant).await?;

    assert_state(app.get(&url).await, "login");
    app.post(&url).form(registration()).await.assert_forbidden();

    assert_state(app.get(&url).acting_as(&user).await, "accept");
    app.put(format!("/invitations/{}", membership.id))
        .acting_as(&user)
        .await
        .assert_redirect_to("/account");

    assert_eq!(held(&tenant, &user).await?, ["hrms.access"]);
    assert_eq!(
        Membership::find_or_fail(membership.id).await?.status,
        MembershipStatus::Active
    );

    Ok(())
}

#[laravel::test]
async fn signing_in_brings_one_back_to_the_link(app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms().await?;
    let user = User::factory().state(|user, _| user.email(EMAIL)).create().await?;
    let (membership, url) = invite(&tenant).await?;
    let query = url.split_once('?').expect("a signature").1;
    let sign_in = format!("/activate/{}/sign-in?{query}", membership.id);

    app.get(&sign_in).await.assert_redirect_to("/login");
    app.get(&sign_in)
        .acting_as(&user)
        .await
        .assert_redirect_to(format!("/activate/{}?{query}", membership.id));

    Ok(())
}

#[laravel::test]
async fn someone_else_signed_in_cannot_accept(app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms().await?;
    let (_, url) = invite(&tenant).await?;
    let stranger = User::factory().create().await?;

    assert_state(app.get(&url).acting_as(&stranger).await, "wrong_account");
    app.post(&url)
        .acting_as(&stranger)
        .form(registration())
        .await
        .assert_forbidden();

    assert!(User::first_where(User::email.eq(EMAIL)).await?.is_none());

    Ok(())
}

#[laravel::test]
async fn an_expired_or_edited_link_says_so(app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms().await?;
    let (_, url) = invite(&tenant).await?;

    assert_state(app.get(format!("{url}0")).await, "expired");

    app.travel(8.days());
    assert_state(app.get(&url).await, "expired");
    app.post(&url).form(registration()).await.assert_forbidden();

    Ok(())
}

#[laravel::test]
async fn a_used_link_cannot_set_the_password_again(app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms().await?;
    let (_, url) = invite(&tenant).await?;
    app.post(&url).form(registration()).await.assert_redirect_to("/account");

    assert_state(app.get(&url).await, "expired");
    app.post(&url).form(registration()).await.assert_forbidden();

    app.assert_database_count("users", 2).await;

    Ok(())
}

#[laravel::test]
async fn switching_access_off_after_inviting_gives_an_account_without_access(app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms().await?;
    let (_, url) = invite(&tenant).await?;

    switch(&tenant, false).await?;
    app.post(&url).form(registration()).await.assert_redirect_to("/account");

    assert!(held(&tenant, &budi().await?).await?.is_empty());

    Ok(())
}

#[laravel::test]
async fn a_cancelled_invitation_cannot_be_activated(app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms().await?;
    let (membership, url) = invite(&tenant).await?;

    tenants::remove(&tenant, membership).await?;

    assert_state(app.get(&url).await, "expired");
    app.post(&url).form(registration()).await.assert_forbidden();

    Ok(())
}
