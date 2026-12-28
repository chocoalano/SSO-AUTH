use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::actions::{billing, tenants};
use crate::http::handlers::tenant_applications::{AppParam, find};
use crate::http::handlers::tenants::shell;
use crate::models::{Tenant, TenantPolicy, User};
use crate::support::catalog::Catalog;

/// What activating an application would do, for the owner to confirm.
pub async fn show(
    Authenticated(user): Authenticated<User>,
    tenant: Tenant,
    Params(params): Params<AppParam>,
) -> laravel::Result<Page> {
    user.authorize(TenantPolicy::manage, &tenant).await?;
    let app = find(&params.app).await?;
    let active = tenants::active_applications(&tenant).await?;
    let prices = billing::prices().await?;
    let owed = billing::owed(&tenant, &app).await?;
    let catalog = Catalog::load().await?;
    let plan: Vec<Value> = catalog
        .plan_for(&app)
        .into_iter()
        .map(|step| {
            json!({
                "code": step.code,
                "area": step.area,
                "group": step.category,
                "active": active.iter().any(|candidate| candidate.code == step.code),
                "price": billing::price_of(&prices, &step.code),
            })
        })
        .collect();

    Ok(inertia::render(
        "console/InstallPlan",
        props! {
            console => shell(&user, Some(&tenant)).await?,
            target => app.code,
            plan => plan,
            // Per month, for the steps that have no paid time left.
            owed => owed.iter().map(|(_, price)| price).sum::<i64>(),
            periods => billing::PERIODS,
        },
    ))
}
