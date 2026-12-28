use app::actions::app_grants::{self, Who};
use app::actions::{access, oauth, tenants};
use app::mail::AppAccessDigest;
use app::models::{Membership, OauthClient, Role, Tenant, TenantApplication, User};
use laravel::mail;
use laravel::model::update;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;

struct Hrms {
    tenant: Tenant,
    owner: User,
    client: OauthClient,
}

impl Hrms {
    async fn grant(&self, email: &str) -> laravel::Result<()> {
        app_grants::grant(&self.tenant, &self.client, &self.owner, email, "Budi").await?;

        Ok(())
    }

    async fn revoke(&self, email: &str) -> laravel::Result<()> {
        app_grants::revoke(&self.tenant, &self.client, None, Who::Email(email.to_owned())).await?;

        Ok(())
    }

    fn clean_up(&self, since: &str) -> String {
        format!("app-access:revoke {} --since {since}", self.client.client_id)
    }
}

async fn client(code: &str) -> laravel::Result<OauthClient> {
    let (client, _) = oauth::register_client(code, &["http://localhost:4001/callback".to_owned()], None, true).await?;

    oauth::link_to_application(client, code, None).await
}

async fn switch(tenant: &Tenant, code: &str) -> laravel::Result<()> {
    update!(TenantApplication::query().filter(
        TenantApplication::tenant_id.eq(tenant.id) & TenantApplication::app_code.eq(code)
    ) {
        manages_access: true
    })
    .await?;

    Ok(())
}

async fn hrms() -> laravel::Result<Hrms> {
    let owner = User::factory().create().await?;
    let tenant = tenants::create(&owner, "PT Maju Jaya", "maju-jaya").await?;
    tenants::activate(&tenant, "hrms").await?;
    switch(&tenant, "HRMS").await?;

    Ok(Hrms {
        tenant,
        owner,
        client: client("hrms").await?,
    })
}

async fn member(tenant: &Tenant, role: Role) -> laravel::Result<User> {
    let user = User::factory().create().await?;
    let membership = tenants::invite(tenant, &user.email, role).await?;
    tenants::accept(membership, &user).await?;

    Ok(user)
}

async fn membership_of(email: &str) -> laravel::Result<Option<Membership>> {
    Membership::first_where(Membership::email.eq(email)).await
}

async fn held(tenant: &Tenant, user: &User) -> laravel::Result<Vec<String>> {
    access::permissions(tenant.id, user.id, "HRMS").await
}

/// Lets an hour pass and returns the moment a clean-up would start from.
fn an_hour_later(app: &Application) -> String {
    app.travel(1.hours());
    let since = laravel::now().timestamp().to_string();
    app.travel(1.minutes());

    since
}

#[laravel::test]
async fn managers_hear_once_about_what_an_app_did(app: Application) -> laravel::Result<()> {
    let hrms = hrms().await?;
    let admin = member(&hrms.tenant, Role::Admin).await?;
    member(&hrms.tenant, Role::Member).await?;
    hrms.grant("budi@example.com").await?;
    hrms.grant("sari@example.com").await?;
    hrms.revoke("sari@example.com").await?;
    let mail = mail::fake();

    app.command("app-access:report").await.assert_successful();

    let sent = mail.queued::<AppAccessDigest>();
    assert_eq!(sent.len(), 2);
    for manager in [&hrms.owner.email, &admin.email] {
        mail.assert_queued_where::<AppAccessDigest>(|email| email.has_to(manager));
    }
    let digest = sent[0].mailable();
    assert_eq!(
        (digest.application.as_str(), digest.granted, digest.revoked),
        ("HRMS", 2, 1)
    );

    app.command("app-access:report").await.assert_successful();
    assert_eq!(mail.queued::<AppAccessDigest>().len(), 2);

    Ok(())
}

#[laravel::test]
async fn nothing_to_report_sends_nothing(app: Application) -> laravel::Result<()> {
    hrms().await?;
    let mail = mail::fake();

    app.command("app-access:report").await.assert_successful();

    assert!(mail.queued::<AppAccessDigest>().is_empty());

    Ok(())
}

#[laravel::test]
async fn cleaning_up_withdraws_only_what_was_granted_since(app: Application) -> laravel::Result<()> {
    let hrms = hrms().await?;
    let existing = member(&hrms.tenant, Role::Member).await?;
    hrms.grant("lama@example.com").await?;
    let since = an_hour_later(&app);
    hrms.grant("baru@example.com").await?;
    hrms.grant(&existing.email).await?;

    app.command(&hrms.clean_up(&since))
        .await
        .assert_successful()
        .assert_output_contains("baru@example.com")
        .assert_output_missing("lama@example.com");

    assert!(membership_of("lama@example.com").await?.is_some());
    assert!(membership_of("baru@example.com").await?.is_none());
    assert!(held(&hrms.tenant, &existing).await?.is_empty());
    assert!(membership_of(&existing.email).await?.is_some());
    app.assert_database_has("audit_events", json!({ "action": "app_access_withdrawn_by_operator" }))
        .await;

    Ok(())
}

#[laravel::test]
async fn cleaning_up_removes_the_employees_the_application_made(app: Application) -> laravel::Result<()> {
    let hrms = hrms().await?;
    let since = an_hour_later(&app);
    let user = User::factory().create().await?;
    hrms.grant(&user.email).await?;
    let membership = membership_of(&user.email).await?.expect("invited");
    tenants::accept(membership, &user).await?;

    app.command(&hrms.clean_up(&since)).await.assert_successful();

    assert!(membership_of(&user.email).await?.is_none());
    assert!(held(&hrms.tenant, &user).await?.is_empty());

    Ok(())
}

#[laravel::test]
async fn cleaning_up_keeps_access_the_console_gave(app: Application) -> laravel::Result<()> {
    let hrms = hrms().await?;
    let since = an_hour_later(&app);
    let already = member(&hrms.tenant, Role::Member).await?;
    access::set(hrms.tenant.id, already.id, "HRMS", access::Level::User).await?;
    hrms.grant(&already.email).await?;
    // The application gave and took back; what is held now came from the console.
    let returned = member(&hrms.tenant, Role::Member).await?;
    hrms.grant(&returned.email).await?;
    hrms.revoke(&returned.email).await?;
    access::set(hrms.tenant.id, returned.id, "HRMS", access::Level::User).await?;
    let promoted = member(&hrms.tenant, Role::Member).await?;
    hrms.grant(&promoted.email).await?;
    access::set(hrms.tenant.id, promoted.id, "HRMS", access::Level::Admin).await?;

    app.command(&hrms.clean_up(&since))
        .await
        .assert_successful()
        .assert_output_contains(&promoted.email)
        .assert_output_missing(&already.email);

    assert_eq!(held(&hrms.tenant, &already).await?, ["hrms.access"]);
    assert_eq!(held(&hrms.tenant, &returned).await?, ["hrms.access"]);
    assert_eq!(held(&hrms.tenant, &promoted).await?, ["hrms.access", "hrms.manage"]);

    Ok(())
}

#[laravel::test]
async fn an_invitation_another_application_needs_survives_clean_up(app: Application) -> laravel::Result<()> {
    let hrms = hrms().await?;
    tenants::activate(&hrms.tenant, "fatms").await?;
    switch(&hrms.tenant, "FATMS").await?;
    let fatms = client("fatms").await?;
    let since = an_hour_later(&app);
    hrms.grant("budi@example.com").await?;
    app_grants::grant(&hrms.tenant, &fatms, &hrms.owner, "budi@example.com", "Budi").await?;

    app.command(&hrms.clean_up(&since)).await.assert_successful();

    let user = User::factory().create().await?;
    let mut membership = membership_of("budi@example.com").await?.expect("still invited");
    update!(membership {
        email: user.email.clone()
    })
    .await?;
    tenants::accept(membership, &user).await?;
    assert!(held(&hrms.tenant, &user).await?.is_empty());
    assert_eq!(
        access::permissions(hrms.tenant.id, user.id, "FATMS").await?,
        ["fatms.access"]
    );

    Ok(())
}

#[laravel::test]
async fn a_dry_run_changes_nothing(app: Application) -> laravel::Result<()> {
    let hrms = hrms().await?;
    let since = an_hour_later(&app);
    hrms.grant("budi@example.com").await?;

    app.command(&format!("{} --dry-run", hrms.clean_up(&since)))
        .await
        .assert_successful()
        .assert_output_contains("budi@example.com");

    assert!(membership_of("budi@example.com").await?.is_some());

    app.command(&hrms.clean_up(&since))
        .await
        .assert_successful()
        .assert_output_contains("budi@example.com");

    Ok(())
}

#[laravel::test]
async fn an_unknown_client_or_time_is_an_error(app: Application) -> laravel::Result<()> {
    let hrms = hrms().await?;

    app.command("app-access:revoke tidak-ada --since 2026-01-01T00:00:00Z")
        .await
        .assert_failed()
        .assert_error_output_contains("tidak-ada");
    app.command(&hrms.clean_up("kemarin"))
        .await
        .assert_failed()
        .assert_error_output_contains("kemarin");

    Ok(())
}
