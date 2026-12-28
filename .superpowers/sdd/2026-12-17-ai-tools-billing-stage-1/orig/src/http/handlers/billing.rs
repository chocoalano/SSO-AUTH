use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::Dates;
use serde_json::{Value, json};

use crate::actions::billing;
use crate::http::handlers::tenants::shell;
use crate::models::{Invoice, Subscription, Tenant, TenantPolicy, User};

pub async fn index(Authenticated(user): Authenticated<User>, tenant: Tenant) -> laravel::Result<Page> {
    user.authorize(TenantPolicy::manage, &tenant).await?;
    let invoices: Vec<Invoice> = Invoice::query()
        .filter(Invoice::tenant_id.eq(tenant.id))
        .order_by(Invoice::id.desc())
        .limit(50)
        .get()
        .await?;

    Ok(inertia::render(
        "console/Billing",
        props! {
            console => shell(&user, Some(&tenant)).await?,
            enabled => billing::enforced(),
            payable => billing::can_pay(),
            subscriptions => subscriptions(&tenant).await?,
            invoices => invoices,
            periods => billing::PERIODS,
        },
    ))
}

/// What the tenant pays for, and how close each subscription is to running out.
pub async fn subscriptions(tenant: &Tenant) -> laravel::Result<Vec<Value>> {
    let prices = billing::prices().await?;
    let now = laravel::now().timestamp();

    Ok(Subscription::query()
        .filter(Subscription::tenant_id.eq(tenant.id))
        .order_by(Subscription::app_code.asc())
        .get()
        .await?
        .into_iter()
        .filter_map(|paid| {
            let price = billing::price_of(&prices, &paid.app_code)?;
            let grace_ends = paid.ends_at.plus(billing::GRACE_DAYS.days());
            let state = match () {
                _ if grace_ends < now => "lapsed",
                _ if paid.ends_at <= now => "grace",
                _ if paid.ends_at.minus(billing::GRACE_DAYS.days()) <= now => "ending",
                _ => "paid",
            };

            Some(json!({ "app": paid.app_code, "price": price, "endsAt": paid.ends_at, "state": state }))
        })
        .collect())
}
