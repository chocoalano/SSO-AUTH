use app::actions::{access, oauth, tenants};
use app::mail::{AccessGranted, EmployeeInvitation, TenantInvitation};
use app::models::{AppAccessGrant, AuditEvent, Membership, MembershipStatus, Role, Tenant, TenantApplication, User};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use laravel::mail;
use laravel::model::update;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use serde_json::Value;

const CALLBACK: &str = "http://localhost:4001/callback";

/// An application's client credentials and the token of the person using it.
struct Caller {
    tenant: Tenant,
    owner: User,
    client: u64,
    basic: String,
    token: String,
}

impl Caller {
    async fn grant(&self, app: &Application, people: Value) -> TestResponse {
        app.post(format!("/api/tenants/{}/app-access", self.tenant.public_id))
            .header("authorization", &self.basic)
            .json(json!({ "actor_token": self.token, "people": people }))
            .await
    }

    async fn revoke(&self, app: &Application, who: Value) -> TestResponse {
        app.post(format!("/api/tenants/{}/app-access/revocations", self.tenant.public_id))
            .header("authorization", &self.basic)
            .json(who)
            .await
    }
}

fn budi() -> Value {
    json!([{ "email": "budi@example.com", "name": "Budi Santoso" }])
}

async fn switch(tenant: &Tenant, code: &str, on: bool) -> laravel::Result<()> {
    update!(TenantApplication::query().filter(
        TenantApplication::tenant_id.eq(tenant.id) & TenantApplication::app_code.eq(code)
    ) {
        manages_access: on
    })
    .await?;

    Ok(())
}

/// A confidential client of an application, as `Basic` credentials.
async fn client(code: &str) -> laravel::Result<(u64, String)> {
    let (client, secret) = oauth::register_client(code, &[CALLBACK.to_owned()], None, true).await?;
    let client = oauth::link_to_application(client, code, None).await?;
    let credentials = format!("{}:{}", client.client_id, secret.expect("a secret"));

    Ok((client.id, format!("Basic {}", STANDARD.encode(credentials))))
}

/// A tenant that lets HRMS manage access, with its owner signed in to HRMS.
async fn hrms() -> laravel::Result<Caller> {
    let owner = User::factory().create().await?;
    let tenant = tenants::create(&owner, "PT Maju Jaya", "maju-jaya").await?;
    tenants::activate(&tenant, "hrms").await?;
    switch(&tenant, "HRMS", true).await?;
    let (id, basic) = client("hrms").await?;
    let token = oauth::issue_tokens(id, owner.id).await?.access_token;

    Ok(Caller {
        tenant,
        owner,
        client: id,
        basic,
        token,
    })
}

async fn member(tenant: &Tenant, role: Role) -> laravel::Result<(User, Membership)> {
    let user = User::factory().create().await?;
    let membership = tenants::invite(tenant, &user.email, role).await?;
    let membership = tenants::accept(membership, &user).await?;

    Ok((user, membership))
}

async fn membership_of(email: &str) -> laravel::Result<Option<Membership>> {
    Membership::first_where(Membership::email.eq(email)).await
}

async fn held(tenant: &Tenant, user: &User, code: &str) -> laravel::Result<Vec<String>> {
    access::permissions(tenant.id, user.id, code).await
}

async fn grants() -> laravel::Result<u64> {
    AppAccessGrant::query().count().await
}

#[laravel::test]
async fn an_app_invites_an_employee(app: Application) -> laravel::Result<()> {
    let hrms = hrms().await?;
    let mail = mail::fake();

    hrms.grant(&app, budi())
        .await
        .assert_ok()
        .assert_json_path("results.0.email", "budi@example.com")
        .assert_json_path("results.0.status", "invited");

    let membership = membership_of("budi@example.com").await?.expect("an invitation");
    assert_eq!(membership.role, Role::Employee);
    assert_eq!(membership.status, MembershipStatus::Invited);
    mail.assert_queued_where::<EmployeeInvitation>(|email| email.has_to("budi@example.com"));
    assert_eq!(grants().await?, 1);
    app.assert_database_has(
        "audit_events",
        json!({ "action": "app_access_granted_by_app", "user_id": hrms.owner.id }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn an_active_member_gets_access_and_a_notice(app: Application) -> laravel::Result<()> {
    let hrms = hrms().await?;
    let (user, _) = member(&hrms.tenant, Role::Member).await?;
    let mail = mail::fake();

    hrms.grant(&app, json!([{ "email": user.email, "name": user.name }]))
        .await
        .assert_ok()
        .assert_json_path("results.0.status", "active")
        .assert_json_path("results.0.sub", user.public_id.to_string());

    assert_eq!(held(&hrms.tenant, &user, "HRMS").await?, ["hrms.access"]);
    mail.assert_queued_where::<AccessGranted>(|email| email.has_to(&user.email));

    Ok(())
}

#[laravel::test]
async fn an_admin_of_the_app_is_not_downgraded(app: Application) -> laravel::Result<()> {
    let hrms = hrms().await?;
    let (user, _) = member(&hrms.tenant, Role::Member).await?;
    access::set(hrms.tenant.id, user.id, "HRMS", access::Level::Admin).await?;

    hrms.grant(&app, json!([{ "email": user.email, "name": user.name }]))
        .await
        .assert_ok()
        .assert_json_path("results.0.status", "active");

    assert_eq!(held(&hrms.tenant, &user, "HRMS").await?, ["hrms.access", "hrms.manage"]);
    assert_eq!(grants().await?, 0);

    Ok(())
}

#[laravel::test]
async fn a_suspended_member_is_refused(app: Application) -> laravel::Result<()> {
    let hrms = hrms().await?;
    let (user, membership) = member(&hrms.tenant, Role::Member).await?;
    tenants::suspend(&hrms.tenant, membership).await?;

    hrms.grant(&app, json!([{ "email": user.email, "name": user.name }]))
        .await
        .assert_ok()
        .assert_json_path("results.0.status", "refused");

    assert_eq!(
        membership_of(&user.email).await?.expect("still there").status,
        MembershipStatus::Suspended
    );
    assert_eq!(grants().await?, 0);

    Ok(())
}

#[laravel::test]
async fn repeating_a_request_sends_one_mail_for_a_while(app: Application) -> laravel::Result<()> {
    let hrms = hrms().await?;
    let mail = mail::fake();

    hrms.grant(&app, budi()).await.assert_ok();
    hrms.grant(&app, budi())
        .await
        .assert_ok()
        .assert_json_path("results.0.status", "invited");

    assert_eq!(mail.queued::<EmployeeInvitation>().len(), 1);
    assert_eq!(grants().await?, 1);
    app.assert_database_count("memberships", 2).await;

    app.travel(11.minutes());
    // The actor's token lasts 15 minutes, so it is still good here.
    hrms.grant(&app, budi()).await.assert_ok();

    assert_eq!(mail.queued::<EmployeeInvitation>().len(), 2);
    assert_eq!(grants().await?, 1);

    Ok(())
}

#[laravel::test]
async fn an_address_is_matched_however_it_is_written(app: Application) -> laravel::Result<()> {
    let hrms = hrms().await?;

    hrms.grant(&app, budi()).await.assert_ok();
    hrms.grant(&app, json!([{ "email": "  Budi@Example.com ", "name": "Budi" }]))
        .await
        .assert_ok()
        .assert_json_path("results.0.email", "budi@example.com")
        .assert_json_path("results.0.status", "invited");

    app.assert_database_count("memberships", 2).await;

    Ok(())
}

#[laravel::test]
async fn a_console_invitation_keeps_its_role_and_mail(app: Application) -> laravel::Result<()> {
    let hrms = hrms().await?;
    tenants::invite(&hrms.tenant, "budi@example.com", Role::Admin).await?;
    let mail = mail::fake();

    hrms.grant(&app, budi())
        .await
        .assert_ok()
        .assert_json_path("results.0.status", "invited");

    assert_eq!(
        membership_of("budi@example.com").await?.expect("invited").role,
        Role::Admin
    );
    mail.assert_queued_where::<TenantInvitation>(|email| email.has_to("budi@example.com"));
    assert!(mail.queued::<EmployeeInvitation>().is_empty());

    Ok(())
}

#[laravel::test]
async fn one_bad_entry_does_not_fail_the_others(app: Application) -> laravel::Result<()> {
    let hrms = hrms().await?;

    hrms.grant(
        &app,
        json!([
            { "email": "bukan-email", "name": "Salah" },
            { "email": "sari@example.com", "name": "" },
            { "email": "budi@example.com", "name": "Budi" },
        ]),
    )
    .await
    .assert_ok()
    .assert_json_path("results.0.status", "refused")
    .assert_json_path("results.1.status", "refused")
    .assert_json_path("results.2.status", "invited");

    Ok(())
}

#[laravel::test]
async fn the_secret_alone_cannot_invite(app: Application) -> laravel::Result<()> {
    let mut hrms = hrms().await?;
    hrms.token = String::new();

    hrms.grant(&app, budi())
        .await
        .assert_unauthorized()
        .assert_json_path("error", "invalid_actor");

    assert!(membership_of("budi@example.com").await?.is_none());

    Ok(())
}

#[laravel::test]
async fn an_expired_or_borrowed_token_is_refused(app: Application) -> laravel::Result<()> {
    let mut hrms = hrms().await?;

    let (other, _) = client("hrms").await?;
    let borrowed = oauth::issue_tokens(other, hrms.owner.id).await?.access_token;
    let own = std::mem::replace(&mut hrms.token, borrowed);
    hrms.grant(&app, budi())
        .await
        .assert_unauthorized()
        .assert_json_path("error", "invalid_actor");

    hrms.token = own;
    app.travel(16.minutes());
    hrms.grant(&app, budi())
        .await
        .assert_unauthorized()
        .assert_json_path("error", "invalid_actor");

    assert!(membership_of("budi@example.com").await?.is_none());

    Ok(())
}

#[laravel::test]
async fn an_employee_or_someone_without_the_app_cannot_act(app: Application) -> laravel::Result<()> {
    let mut hrms = hrms().await?;
    let (employee, _) = member(&hrms.tenant, Role::Employee).await?;
    access::set(hrms.tenant.id, employee.id, "HRMS", access::Level::User).await?;
    let (plain, _) = member(&hrms.tenant, Role::Member).await?;

    for user in [employee, plain] {
        hrms.token = oauth::issue_tokens(hrms.client, user.id).await?.access_token;
        hrms.grant(&app, budi())
            .await
            .assert_forbidden()
            .assert_json_path("error", "actor_not_allowed");
    }

    Ok(())
}

#[laravel::test]
async fn a_wrong_secret_or_a_public_client_is_refused(app: Application) -> laravel::Result<()> {
    let mut hrms = hrms().await?;

    hrms.basic = format!("Basic {}", STANDARD.encode("tidak-ada:salah"));
    hrms.grant(&app, budi())
        .await
        .assert_unauthorized()
        .assert_json_path("error", "invalid_client");

    let (public, _) = oauth::register_client("Ponsel", &[CALLBACK.to_owned()], None, false).await?;
    let public = oauth::link_to_application(public, "hrms", None).await?;
    hrms.basic = format!("Basic {}", STANDARD.encode(format!("{}:", public.client_id)));
    hrms.grant(&app, budi())
        .await
        .assert_unauthorized()
        .assert_json_path("error", "invalid_client");

    Ok(())
}

#[laravel::test]
async fn it_waits_for_the_tenant_to_allow_it(app: Application) -> laravel::Result<()> {
    let hrms = hrms().await?;
    switch(&hrms.tenant, "HRMS", false).await?;

    hrms.grant(&app, budi())
        .await
        .assert_forbidden()
        .assert_json_path("error", "not_enabled");

    assert!(membership_of("budi@example.com").await?.is_none());

    Ok(())
}

#[laravel::test]
async fn a_tenant_without_the_application_is_refused(app: Application) -> laravel::Result<()> {
    let mut hrms = hrms().await?;
    let other = tenants::create(&hrms.owner, "PT Sinar Baru", "sinar-baru").await?;
    hrms.tenant = other;

    hrms.grant(&app, budi())
        .await
        .assert_forbidden()
        .assert_json_path("error", "application_unavailable");

    Ok(())
}

#[laravel::test]
async fn the_application_comes_from_the_client(app: Application) -> laravel::Result<()> {
    let mut hrms = hrms().await?;
    let (fatms, basic) = client("fatms").await?;
    hrms.basic = basic;
    hrms.token = oauth::issue_tokens(fatms, hrms.owner.id).await?.access_token;

    hrms.grant(&app, budi())
        .await
        .assert_forbidden()
        .assert_json_path("error", "application_unavailable");

    Ok(())
}

#[laravel::test]
async fn a_request_holds_one_to_a_hundred_people(app: Application) -> laravel::Result<()> {
    let hrms = hrms().await?;
    let many: Vec<Value> = (0..101)
        .map(|number| json!({ "email": format!("karyawan{number}@example.com"), "name": "K" }))
        .collect();

    hrms.grant(&app, json!(many)).await.assert_unprocessable();
    hrms.grant(&app, json!([])).await.assert_unprocessable();

    assert_eq!(grants().await?, 0);

    Ok(())
}

#[laravel::test]
async fn each_client_gets_sixty_requests_a_minute(app: Application) -> laravel::Result<()> {
    let hrms = hrms().await?;

    app.freeze_time();
    for _ in 0..60 {
        hrms.grant(&app, budi()).await.assert_ok();
    }
    hrms.grant(&app, budi()).await.assert_status(429);

    Ok(())
}

fn limited_to_two() -> Application {
    app::testing::configure()
        .with_env("APP_ACCESS_DAILY_LIMIT", "2")
        .create()
}

#[laravel::test(app = limited_to_two)]
async fn new_people_stop_at_the_daily_limit(app: Application) -> laravel::Result<()> {
    let mut hrms = hrms().await?;
    let three: Vec<Value> = ["a", "b", "c"]
        .iter()
        .map(|name| json!({ "email": format!("{name}@example.com"), "name": name }))
        .collect();

    hrms.grant(&app, json!(three))
        .await
        .assert_ok()
        .assert_json_path("results.1.status", "invited")
        .assert_json_path("results.2.status", "limited");
    // Someone already invited is not a new person.
    hrms.grant(&app, json!([three[0]]))
        .await
        .assert_json_path("results.0.status", "invited");

    app.travel(25.hours());
    hrms.token = oauth::issue_tokens(hrms.client, hrms.owner.id).await?.access_token;
    hrms.grant(&app, json!([three[2]]))
        .await
        .assert_json_path("results.0.status", "invited");

    Ok(())
}

fn email_of(address: &str) -> Value {
    json!({ "email": address })
}

/// The same tenant seen by FATMS, which it also lets manage access.
async fn and_fatms(hrms: &Caller) -> laravel::Result<Caller> {
    tenants::activate(&hrms.tenant, "fatms").await?;
    switch(&hrms.tenant, "FATMS", true).await?;
    let (id, basic) = client("fatms").await?;

    Ok(Caller {
        tenant: hrms.tenant.clone(),
        owner: hrms.owner.clone(),
        client: id,
        basic,
        token: oauth::issue_tokens(id, hrms.owner.id).await?.access_token,
    })
}

#[laravel::test]
async fn revoking_closes_only_that_application(app: Application) -> laravel::Result<()> {
    let hrms = hrms().await?;
    let fatms = and_fatms(&hrms).await?;
    let (user, _) = member(&hrms.tenant, Role::Member).await?;
    access::set(hrms.tenant.id, user.id, "HRMS", access::Level::User).await?;
    access::set(fatms.tenant.id, user.id, "FATMS", access::Level::User).await?;

    hrms.revoke(&app, json!({ "sub": user.public_id, "actor": hrms.owner.public_id }))
        .await
        .assert_ok()
        .assert_json_path("revoked", true);

    assert!(held(&hrms.tenant, &user, "HRMS").await?.is_empty());
    assert_eq!(held(&hrms.tenant, &user, "FATMS").await?, ["fatms.access"]);
    assert!(membership_of(&user.email).await?.is_some());
    assert_eq!(grants().await?, 1);
    // Who the application says pressed the button is not proof, so the log doesn't say they did it.
    let logged = AuditEvent::first_where(AuditEvent::action.eq("app_access_revoked_by_app"))
        .await?
        .expect("logged");
    assert_eq!(logged.user_id, None);
    assert_eq!(
        logged.target.expect("a target"),
        format!("{} · HRMS · menurut aplikasi oleh {}", user.email, hrms.owner.email)
    );

    Ok(())
}

#[laravel::test]
async fn revoking_cancels_a_waiting_invitation(app: Application) -> laravel::Result<()> {
    let hrms = hrms().await?;
    hrms.grant(&app, budi()).await.assert_ok();

    hrms.revoke(&app, email_of(" Budi@Example.com "))
        .await
        .assert_ok()
        .assert_json_path("revoked", true);

    assert!(membership_of("budi@example.com").await?.is_none());

    Ok(())
}

#[laravel::test]
async fn an_invitation_another_application_needs_stays(app: Application) -> laravel::Result<()> {
    let hrms = hrms().await?;
    let fatms = and_fatms(&hrms).await?;
    let mail = mail::fake();
    fatms.grant(&app, budi()).await.assert_ok();
    hrms.grant(&app, budi()).await.assert_ok();

    hrms.revoke(&app, email_of("budi@example.com"))
        .await
        .assert_ok()
        .assert_json_path("revoked", true);

    assert!(membership_of("budi@example.com").await?.is_some());
    // The activation page must not name the application that was just taken away.
    let url = mail.queued::<EmployeeInvitation>()[0].mailable().url.clone();
    app.get(&url)
        .await
        .assert_inertia()
        .component("auth/Activate")
        .equals("application", "FATMS");

    Ok(())
}

#[laravel::test]
async fn owners_and_app_admins_are_protected(app: Application) -> laravel::Result<()> {
    let hrms = hrms().await?;
    let (admin, _) = member(&hrms.tenant, Role::Member).await?;
    access::set(hrms.tenant.id, admin.id, "HRMS", access::Level::Admin).await?;
    tenants::invite(&hrms.tenant, "budi@example.com", Role::Admin).await?;

    for email in [&hrms.owner.email, &admin.email, "budi@example.com"] {
        hrms.revoke(&app, email_of(email))
            .await
            .assert_unprocessable()
            .assert_json_path("error", "protected");
    }

    assert_eq!(
        held(&hrms.tenant, &admin, "HRMS").await?,
        ["hrms.access", "hrms.manage"]
    );
    assert_eq!(
        held(&hrms.tenant, &hrms.owner, "HRMS").await?,
        ["hrms.access", "hrms.manage"]
    );
    assert!(membership_of("budi@example.com").await?.is_some());

    Ok(())
}

#[laravel::test]
async fn revoking_someone_unknown_succeeds(app: Application) -> laravel::Result<()> {
    let hrms = hrms().await?;

    for who in [email_of("siapa@example.com"), json!({ "sub": "bukan-uuid" })] {
        hrms.revoke(&app, who)
            .await
            .assert_ok()
            .assert_json_path("revoked", false);
    }

    assert_eq!(grants().await?, 0);

    Ok(())
}

#[laravel::test]
async fn revoking_needs_to_say_who(app: Application) -> laravel::Result<()> {
    let hrms = hrms().await?;

    hrms.revoke(&app, json!({})).await.assert_unprocessable();

    Ok(())
}

#[laravel::test]
async fn revoking_ends_the_applications_tokens(app: Application) -> laravel::Result<()> {
    let hrms = hrms().await?;
    let (user, _) = member(&hrms.tenant, Role::Member).await?;
    access::set(hrms.tenant.id, user.id, "HRMS", access::Level::User).await?;
    let token = oauth::issue_tokens(hrms.client, user.id).await?.access_token;
    let bearer = format!("Bearer {token}");
    app.get("/api/oauth/userinfo")
        .header("authorization", &bearer)
        .await
        .assert_ok();

    hrms.revoke(&app, json!({ "sub": user.public_id })).await.assert_ok();

    app.get("/api/oauth/userinfo")
        .header("authorization", &bearer)
        .await
        .assert_unauthorized();

    Ok(())
}

#[laravel::test]
async fn revocation_needs_the_secret_and_the_switch(app: Application) -> laravel::Result<()> {
    let mut hrms = hrms().await?;
    switch(&hrms.tenant, "HRMS", false).await?;

    hrms.revoke(&app, email_of("budi@example.com"))
        .await
        .assert_forbidden()
        .assert_json_path("error", "not_enabled");

    hrms.basic = format!("Basic {}", STANDARD.encode("tidak-ada:salah"));
    hrms.revoke(&app, email_of("budi@example.com"))
        .await
        .assert_unauthorized()
        .assert_json_path("error", "invalid_client");

    Ok(())
}

#[laravel::test]
async fn each_client_gets_three_hundred_revocations_a_minute(app: Application) -> laravel::Result<()> {
    let hrms = hrms().await?;

    app.freeze_time();
    for _ in 0..300 {
        hrms.revoke(&app, email_of("siapa@example.com")).await.assert_ok();
    }
    hrms.revoke(&app, email_of("siapa@example.com"))
        .await
        .assert_status(429);

    Ok(())
}

#[laravel::test(app = limited_to_two)]
async fn revoking_does_not_return_the_quota(app: Application) -> laravel::Result<()> {
    let hrms = hrms().await?;

    for _ in 0..2 {
        hrms.grant(&app, budi())
            .await
            .assert_json_path("results.0.status", "invited");
        hrms.revoke(&app, email_of("budi@example.com")).await.assert_ok();
    }

    hrms.grant(&app, budi())
        .await
        .assert_json_path("results.0.status", "limited");

    Ok(())
}

#[laravel::test]
async fn cancelling_and_inviting_again_does_not_mail_at_once(app: Application) -> laravel::Result<()> {
    let hrms = hrms().await?;
    let mail = mail::fake();

    hrms.grant(&app, budi()).await.assert_ok();
    hrms.revoke(&app, email_of("budi@example.com")).await.assert_ok();
    hrms.grant(&app, budi())
        .await
        .assert_json_path("results.0.status", "invited");

    assert_eq!(mail.queued::<EmployeeInvitation>().len(), 1);

    Ok(())
}

#[laravel::test(app = limited_to_two)]
async fn invitations_sent_again_count_against_the_daily_mail_allowance(app: Application) -> laravel::Result<()> {
    let hrms = hrms().await?;
    let mail = mail::fake();
    let two = json!([
        { "email": "a@example.com", "name": "A" },
        { "email": "b@example.com", "name": "B" },
    ]);

    hrms.grant(&app, two.clone()).await.assert_ok();
    app.travel(11.minutes());
    hrms.grant(&app, two)
        .await
        .assert_json_path("results.0.status", "limited")
        .assert_json_path("results.1.status", "limited");

    assert_eq!(mail.queued::<EmployeeInvitation>().len(), 2);

    Ok(())
}
