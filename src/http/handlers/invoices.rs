use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde::Deserialize;

use crate::actions::billing;
use crate::http::handlers::tenants::shell;
use crate::midtrans;
use crate::models::{Invoice, InvoiceStatus, Tenant, TenantPolicy, User};

#[derive(Deserialize)]
pub struct InvoiceParam {
    pub invoice: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct NewInvoice {
    /// The application being installed; without one, everything in use is renewed.
    #[validate(max_length(16))]
    app: Option<String>,
    months: i64,
}

/// Midtrans adds this to the address it sends the customer back to.
#[laravel::query]
pub struct Return {
    order_id: Option<String>,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    tenant: Tenant,
    Valid(form): Valid<NewInvoice>,
) -> laravel::Result<Redirect> {
    user.authorize(TenantPolicy::manage, &tenant).await?;

    let invoice = billing::invoice(&tenant, &user, form.app.as_deref(), form.months).await?;

    Ok(Redirect::to(format!(
        "/t/{}/billing/invoices/{}",
        tenant.slug, invoice.number
    )))
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    tenant: Tenant,
    Params(params): Params<InvoiceParam>,
    Query(back): Query<Return>,
) -> laravel::Result<Page> {
    user.authorize(TenantPolicy::manage, &tenant).await?;
    let mut invoice = find(&tenant, &params.invoice).await?;

    // The customer is back from paying: ask at once instead of waiting for the notification.
    if back.order_id.is_some() && invoice.status == InvoiceStatus::Pending && billing::sync(&invoice).await.is_ok() {
        invoice = find(&tenant, &params.invoice).await?;
    }

    Ok(inertia::render(
        "console/Invoice",
        props! {
            console => shell(&user, Some(&tenant)).await?,
            lines => billing::lines_of(&invoice).await?,
            invoice => invoice,
            payable => billing::can_pay(),
            sandbox => !midtrans::is_production(),
        },
    ))
}

/// An invoice of this tenant, or a `404`.
pub async fn find(tenant: &Tenant, number: &str) -> laravel::Result<Invoice> {
    Invoice::first_where(Invoice::tenant_id.eq(tenant.id) & Invoice::number.eq(number))
        .await?
        .or_abort(404)
}
