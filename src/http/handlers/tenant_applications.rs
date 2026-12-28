use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::actions::{billing, tenants};
use crate::http::handlers::tenants::shell;
use crate::models::{AuditEvent, BusinessApp, OauthClient, Tenant, TenantPolicy, User};
use crate::support::catalog::Catalog;

#[derive(Deserialize)]
pub struct AppParam {
    pub app: String,
}

pub async fn index(Authenticated(user): Authenticated<User>, tenant: Tenant) -> laravel::Result<Page> {
    let requested = tenants::requested_applications(&tenant).await?;
    let prices = billing::prices().await?;
    let catalog = Catalog::load().await?;
    let mut unpaid = Vec::new();
    for (app, _) in &requested {
        if !billing::lapsed(tenant.id, &catalog.plan_for(app)).await?.is_empty() {
            unpaid.push(app.code.as_str());
        }
    }
    // Only an application that signs in with a secret can ask to manage access.
    let askers: Vec<Option<String>> = OauthClient::query()
        .filter(OauthClient::disabled_at.is_null() & OauthClient::secret_hash.is_not_null())
        .pluck(OauthClient::app_code)
        .await?;
    let applications: Vec<Value> = catalog
        .all()
        .iter()
        // A retired application is listed only for the tenant that has it.
        .filter(|app| !app.is_retired() || requested.iter().any(|(other, _)| other.code == app.code))
        .map(|app| {
            let row = requested
                .iter()
                .find(|(other, _)| other.code == app.code)
                .map(|(_, row)| row);

            json!({
                "code": app.code,
                "area": app.area,
                "summary": app.summary,
                "group": app.category,
                "requires": app.requires,
                "status": row.map(|row| row.status),
                "error": row.and_then(|row| row.error.clone()),
                "price": billing::price_of(&prices, &app.code),
                "unpaid": unpaid.contains(&app.code.as_str()),
                "managesAccess": row
                    .filter(|_| askers.iter().flatten().any(|code| *code == app.code))
                    .map(|row| row.manages_access),
            })
        })
        .collect();

    Ok(inertia::render(
        "console/Applications",
        props! {
            console => shell(&user, Some(&tenant)).await?,
            applications => applications,
        },
    ))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    tenant: Tenant,
    Params(params): Params<AppParam>,
) -> laravel::Result<Redirect> {
    user.authorize(TenantPolicy::manage, &tenant).await?;
    let app = find(&params.app).await?;

    let activated = tenants::activate(&tenant, &app.code).await?;

    if !activated.is_empty() {
        AuditEvent::record_change(&user, &tenant, "application_activated", activated.join(", ")).await?;
    }

    let status = format!(
        "{} sedang disiapkan. Atur siapa yang boleh membukanya di menu Anggota.",
        app.code
    );

    Ok(Redirect::to(format!("/t/{}/apps", tenant.slug)).with("status", status))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    tenant: Tenant,
    Params(params): Params<AppParam>,
) -> laravel::Result<Redirect> {
    user.authorize(TenantPolicy::manage, &tenant).await?;
    let app = find(&params.app).await?;

    tenants::deactivate(&tenant, &app.code).await?;
    AuditEvent::record_change(&user, &tenant, "application_disabled", &app.code).await?;

    Ok(Redirect::to(format!("/t/{}/apps", tenant.slug))
        .with("status", format!("{} dinonaktifkan. Datanya tetap disimpan.", app.code)))
}

/// An application named in the URL, which is a `404` when the catalog doesn't have it.
pub async fn find(code: &str) -> laravel::Result<BusinessApp> {
    Catalog::load().await?.find(code).cloned().or_abort(404)
}
