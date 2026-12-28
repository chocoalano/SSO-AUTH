use app::actions::{access, oauth, tenants};
use app::models::{AppAccessGrant, GrantKind, Membership, OauthClient, Role, Tenant, TenantApplication, User};
use laravel::model::{create, update};
use laravel::testing::prelude::*;

/// A tenant that has activated HRMS and lets it manage access.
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

async fn hrms_client() -> laravel::Result<OauthClient> {
    let (client, _) =
        oauth::register_client("HRMS", &["http://localhost:4001/callback".to_owned()], None, true).await?;

    oauth::link_to_application(client, "hrms", None).await
}

/// An employee invitation with HRMS access waiting on it.
async fn invited(tenant: &Tenant, user: &User) -> laravel::Result<(Membership, AppAccessGrant)> {
    let client = hrms_client().await?;
    let membership = tenants::invite(tenant, &user.email, Role::Employee).await?;
    let grant = create!(AppAccessGrant {
        tenant_id: tenant.id,
        membership_id: Some(membership.id),
        email: membership.email.clone(),
        name: "Budi",
        app_code: "HRMS",
        oauth_client_id: client.id,
        kind: GrantKind::Grant,
    })
    .await?;

    Ok((membership, grant))
}

async fn held(tenant: &Tenant, user: &User) -> laravel::Result<Vec<String>> {
    access::permissions(tenant.id, user.id, "HRMS").await
}

#[laravel::test]
async fn accepting_an_invitation_applies_the_waiting_access(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms().await?;
    let user = User::factory().create().await?;
    let (membership, grant) = invited(&tenant, &user).await?;
    assert!(held(&tenant, &user).await?.is_empty());

    tenants::accept(membership, &user).await?;

    assert_eq!(held(&tenant, &user).await?, ["hrms.access"]);
    assert!(AppAccessGrant::find_or_fail(grant.id).await?.applied_at.is_some());

    Ok(())
}

#[laravel::test]
async fn a_waiting_grant_is_ignored_once_the_tenant_switches_it_off(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms().await?;
    let user = User::factory().create().await?;
    let (membership, _) = invited(&tenant, &user).await?;

    switch(&tenant, false).await?;
    tenants::accept(membership, &user).await?;

    assert!(held(&tenant, &user).await?.is_empty());

    Ok(())
}

#[laravel::test]
async fn a_waiting_grant_is_ignored_once_the_application_is_disabled(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms().await?;
    let user = User::factory().create().await?;
    let (membership, _) = invited(&tenant, &user).await?;

    tenants::deactivate(&tenant, "hrms").await?;
    tenants::accept(membership, &user).await?;

    assert!(held(&tenant, &user).await?.is_empty());

    Ok(())
}

#[laravel::test]
async fn cancelling_the_invitation_keeps_the_record(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms().await?;
    let user = User::factory().create().await?;
    let (membership, grant) = invited(&tenant, &user).await?;

    tenants::remove(&tenant, membership).await?;

    let grant = AppAccessGrant::find_or_fail(grant.id).await?;
    assert_eq!(grant.membership_id, None);

    Ok(())
}
