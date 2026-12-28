//! A tenant's billing, for an application that shows it in its own pages, and its standing, which
//! every application with a secret may ask about.

use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde_json::json;

use crate::actions::{billing, tenants};
use crate::http::handlers::app_access::{self, error};
use crate::models::{ApplicationStatus, BusinessApp, OauthClient, Tenant, TenantApplication, TenantStatus, User};
use crate::support::catalog::Catalog;

/// An application with prerequisites cannot have a billing page, yet has to know when to stop
/// taking work.
pub async fn show(Params(tenant): Params<String>, request: Request) -> laravel::Result<Response> {
    let client = app_access::application_client(request.header("authorization")).await?;
    let (client, tenant, app) = match about(client, &tenant).await? {
        Ok(caller) => caller,
        Err(refusal) => return Ok(refusal),
    };
    rate_limit::attempt(&format!("app-billing-read:{}", client.id), Limit::per_minute(600)).await??;

    let status = billing::status(tenant.id, &app).await?;

    Ok(uncached(json!({
        "status": status.status,
        "ends_at": status.ends_at.map(seconds),
        "grace_ends_at": status.grace_ends_at.map(seconds),
        "monthly_amount": status.monthly_amount,
        "quota": status.quota.map(|quota| json!({
            "credits": quota.credits,
            "starts_at": seconds(quota.starts_at),
            "ends_at": seconds(quota.ends_at),
        })),
    })))
}

/// The client with a billing page behind the request, and the tenant it asks about. The tenant has
/// to have the application switched on, not to have paid for it.
pub async fn caller(
    tenant: &str,
    authorization: Option<&str>,
) -> laravel::Result<Result<(OauthClient, Tenant, BusinessApp), Response>> {
    let client = app_access::application_client(authorization).await?;

    about(client.filter(|client| client.billing_page), tenant).await
}

/// This client, the tenant it names, and its application, which the tenant has switched on.
async fn about(
    client: Option<OauthClient>,
    tenant: &str,
) -> laravel::Result<Result<(OauthClient, Tenant, BusinessApp), Response>> {
    let Some((client, code)) = client.and_then(|client| client.app_code.clone().map(|code| (client, code))) else {
        return Ok(Err(app_access::invalid_client()));
    };
    let unavailable = || {
        Ok(Err(error(
            403,
            "application_unavailable",
            "Aplikasi ini tidak tersedia untuk organisasi tersebut.",
        )))
    };

    let Ok(public_id) = tenant.parse::<Uuid>() else {
        return unavailable();
    };
    let Some(tenant) = Tenant::first_where(Tenant::public_id.eq(public_id)).await? else {
        return unavailable();
    };
    let switched_on = TenantApplication::query()
        .filter(
            TenantApplication::tenant_id.eq(tenant.id)
                & TenantApplication::app_code.eq(&code)
                & TenantApplication::status.eq(ApplicationStatus::Active)
                & TenantApplication::disabled_at.is_null(),
        )
        .exists()
        .await?;
    let app = Catalog::load().await?.find(&code).cloned();

    match app {
        Some(app) if switched_on && tenant.status == TenantStatus::Active => Ok(Ok((client, tenant, app))),
        _ => unavailable(),
    }
}

/// The person behind the token, when they may pay the tenant's bills.
pub async fn actor(
    client: &OauthClient,
    tenant: &Tenant,
    token: Option<&str>,
) -> laravel::Result<Result<User, Response>> {
    let Some(user) = app_access::actor(client, token).await? else {
        return Ok(Err(error(
            401,
            "invalid_actor",
            "Sesi pengguna tidak berlaku. Masuk ulang.",
        )));
    };
    let may_pay = tenants::granting_to(client, user.id)
        .await?
        .iter()
        .any(|grant| grant.tenant.id == tenant.id && grant.permissions.iter().any(|name| name.ends_with(".billing")));

    if !may_pay {
        return Ok(Err(error(
            403,
            "actor_not_allowed",
            "Anda tidak boleh mengurus tagihan organisasi ini.",
        )));
    }

    Ok(Ok(user))
}

pub fn seconds(time: Timestamp) -> i64 {
    time.as_second()
}

pub fn uncached(body: serde_json::Value) -> Response {
    Json(body).with_header("cache-control", "no-store").into_response()
}
