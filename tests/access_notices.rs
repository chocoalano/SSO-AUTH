use app::actions::{access, billing, oauth, oidc, tenants};
use app::jobs::{Notice, NotifyApplication};
use app::models::{Membership, OauthClient, Role, Tenant, User};
use laravel::http::client;
use laravel::queue;
use laravel::testing::prelude::*;
use serde_json::Value;

const CALLBACK: &str = "http://localhost:4001/callback";

/// An application of the catalog that wants to hear about its users.
async fn application(code: &str) -> laravel::Result<OauthClient> {
    let (client, _) = oauth::register_client(code, &[CALLBACK.to_owned()], None, true).await?;
    let client = oauth::link_to_application(client, code, None).await?;

    oauth::set_notification_uris(
        client,
        Some("http://localhost:4001/backchannel-logout"),
        Some("http://localhost:4001/events"),
    )
    .await
}

async fn tenant(slug: &str) -> laravel::Result<(User, Tenant)> {
    let owner = User::factory().create().await?;
    let tenant = tenants::create(&owner, "PT Maju Jaya", slug).await?;
    tenants::activate(&tenant, "hrms").await?;

    Ok((owner, Tenant::find_or_fail(tenant.id).await?))
}

async fn join(tenant: &Tenant, user: &User, app_code: &str) -> laravel::Result<Membership> {
    let membership = tenants::invite(tenant, &user.email, Role::Member).await?;
    let membership = tenants::accept(membership, user).await?;
    access::set(tenant.id, user.id, app_code, access::Level::User).await?;

    Ok(membership)
}

struct Member {
    owner: User,
    tenant: Tenant,
    user: User,
    membership: Membership,
    hrms: OauthClient,
    token: String,
}

/// Someone who may open HRMS and is signed in to it.
async fn signed_in_member() -> laravel::Result<Member> {
    let hrms = application("HRMS").await?;
    let (owner, tenant) = tenant("maju-jaya").await?;
    let user = User::factory().create().await?;
    let user = User::find_or_fail(user.id).await?;
    let membership = join(&tenant, &user, "HRMS").await?;
    let token = oauth::issue_tokens(hrms.id, user.id).await?.access_token;

    Ok(Member {
        owner,
        tenant,
        user,
        membership,
        hrms,
        token,
    })
}

fn told(client: &OauthClient, notice: Notice) -> impl Fn(&NotifyApplication) -> bool {
    let id = client.id;

    move |job| job.oauth_client_id == id && job.notice == notice
}

fn assert_told(queue: &queue::QueueFake, client: &OauthClient, notice: Notice) {
    let expected = told(client, notice);
    queue.assert_pushed_where::<NotifyApplication>(|job| expected(job));
}

async fn assert_signed_out(app: &Application, member: &Member) {
    app.get("/api/oauth/userinfo")
        .token(&member.token)
        .await
        .assert_unauthorized();
    app.assert_database_missing(
        "oauth_tokens",
        json!({ "user_id": member.user.id, "revoked_at": Value::Null }),
    )
    .await;
}

fn member_url(member: &Member) -> String {
    format!("/t/maju-jaya/members/{}", member.membership.id)
}

#[laravel::test]
async fn removing_a_member_signs_them_out_and_says_why(app: Application) -> laravel::Result<()> {
    let member = signed_in_member().await?;
    let queue = queue::fake();

    app.delete(member_url(&member))
        .acting_as(&member.owner)
        .await
        .assert_redirect();

    assert_told(&queue, &member.hrms, Notice::LoggedOut);
    assert_told(&queue, &member.hrms, Notice::AccessChanged);
    assert_signed_out(&app, &member).await;

    Ok(())
}

#[laravel::test]
async fn suspending_a_member_is_announced_and_so_is_letting_them_back(app: Application) -> laravel::Result<()> {
    let member = signed_in_member().await?;
    let queue = queue::fake();

    app.post(format!("{}/suspension", member_url(&member)))
        .acting_as(&member.owner)
        .await
        .assert_redirect();

    assert_told(&queue, &member.hrms, Notice::LoggedOut);
    assert_signed_out(&app, &member).await;

    app.delete(format!("{}/suspension", member_url(&member)))
        .acting_as(&member.owner)
        .await
        .assert_redirect();

    queue.assert_pushed_times::<NotifyApplication>(3);

    Ok(())
}

#[laravel::test]
async fn only_the_application_concerned_hears_about_its_access(app: Application) -> laravel::Result<()> {
    let member = signed_in_member().await?;
    let finance = application("FATMS").await?;
    tenants::activate(&member.tenant, "fatms").await?;
    access::set(member.tenant.id, member.user.id, "FATMS", access::Level::User).await?;
    oauth::issue_tokens(finance.id, member.user.id).await?;
    let queue = queue::fake();

    app.put(format!("{}/apps/hrms", member_url(&member)))
        .acting_as(&member.owner)
        .form([("level", "none")])
        .await
        .assert_redirect();

    queue.assert_pushed_times::<NotifyApplication>(2);
    assert_told(&queue, &member.hrms, Notice::LoggedOut);
    assert_told(&queue, &member.hrms, Notice::AccessChanged);

    Ok(())
}

#[laravel::test]
async fn a_new_level_is_announced_without_signing_anyone_out(app: Application) -> laravel::Result<()> {
    let member = signed_in_member().await?;
    let queue = queue::fake();

    app.put(format!("{}/apps/hrms", member_url(&member)))
        .acting_as(&member.owner)
        .form([("level", "admin")])
        .await
        .assert_redirect();
    app.put(member_url(&member))
        .acting_as(&member.owner)
        .form([("role", "admin")])
        .await
        .assert_redirect();

    queue.assert_pushed_times::<NotifyApplication>(2);
    assert_told(&queue, &member.hrms, Notice::AccessChanged);
    app.get("/api/oauth/userinfo").token(&member.token).await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn access_through_another_tenant_keeps_them_signed_in(app: Application) -> laravel::Result<()> {
    let member = signed_in_member().await?;
    let (_, other) = tenant("sinar-abadi").await?;
    join(&other, &member.user, "HRMS").await?;
    let queue = queue::fake();

    app.delete(member_url(&member))
        .acting_as(&member.owner)
        .await
        .assert_redirect();

    queue.assert_pushed_times::<NotifyApplication>(1);
    assert_told(&queue, &member.hrms, Notice::AccessChanged);
    app.get("/api/oauth/userinfo").token(&member.token).await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn deactivating_the_application_tells_everyone_who_used_it(app: Application) -> laravel::Result<()> {
    let member = signed_in_member().await?;
    let queue = queue::fake();

    app.delete("/t/maju-jaya/apps/hrms")
        .acting_as(&member.owner)
        .await
        .assert_redirect();

    assert_told(&queue, &member.hrms, Notice::LoggedOut);
    assert_told(&queue, &member.hrms, Notice::AccessChanged);
    assert_signed_out(&app, &member).await;

    Ok(())
}

#[laravel::test]
async fn suspending_a_tenant_tells_its_members_applications(app: Application) -> laravel::Result<()> {
    let member = signed_in_member().await?;
    let queue = queue::fake();

    app.command("tenants:suspend maju-jaya").await.assert_successful();

    assert_told(&queue, &member.hrms, Notice::LoggedOut);
    assert_told(&queue, &member.hrms, Notice::AccessChanged);
    assert_signed_out(&app, &member).await;

    Ok(())
}

/// What is sent is read when it is sent, so a delivery that arrives late can't restore old access.
#[laravel::test]
async fn the_notice_lists_what_the_person_may_open_now(app: Application) -> laravel::Result<()> {
    let member = signed_in_member().await?;
    let http = client::fake();
    let send = || {
        app.job(NotifyApplication {
            oauth_client_id: member.hrms.id,
            subject: member.user.public_id.to_string(),
            notice: Notice::AccessChanged,
        })
    };

    send().await.assert_succeeded();
    access::set(member.tenant.id, member.user.id, "HRMS", access::Level::None).await?;
    send().await.assert_succeeded();

    let mut listed = Vec::new();
    for request in http.sent() {
        assert_eq!(request.url(), "http://localhost:4001/events");
        let token = String::from_utf8(request.body().to_vec())?;
        let claims = oidc::read_own(&token).await?.expect("signed by ESAS");
        listed.push(claims["events"]["urn:esas:event:access-changed"].clone());
    }
    assert_eq!(
        listed,
        [
            json!({ "tenants": [{ "id": member.tenant.public_id, "role": "member", "app_role": "user" }] }),
            json!({ "tenants": [] }),
        ]
    );

    Ok(())
}

fn charging() -> Application {
    app::testing::configure()
        .with_env("BILLING_PAYMENTS_ENABLED", "true")
        .with_env("PAYMENT_PROVIDER", "midtrans")
        .with_env("MIDTRANS_SERVER_KEY", "SB-Mid-server-test")
        .with_env("MIDTRANS_MERCHANT", "G123456789")
        .create()
}

/// Nothing happens at the moment a subscription runs out, so a check has to notice.
#[laravel::test(app = charging)]
async fn the_hourly_check_closes_what_a_lapsed_subscription_shut(app: Application) -> laravel::Result<()> {
    let member = signed_in_member().await?;
    billing::set_price("HRMS", 100_000).await?;
    let queue = queue::fake();

    app.command("sso:close-access").await.assert_successful();
    queue.assert_pushed_times::<NotifyApplication>(0);

    app.travel((billing::GRACE_DAYS + 1).days());
    app.command("sso:close-access").await.assert_successful();
    app.command("sso:close-access").await.assert_successful();

    queue.assert_pushed_times::<NotifyApplication>(2);
    assert_told(&queue, &member.hrms, Notice::LoggedOut);
    assert_told(&queue, &member.hrms, Notice::AccessChanged);
    assert_signed_out(&app, &member).await;

    Ok(())
}
