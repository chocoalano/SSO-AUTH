use laravel::inertia::{self, HttpResponse};
use laravel::prelude::*;

use crate::actions::billing;
use crate::http::handlers::invoices::{self, InvoiceParam};
use crate::models::{Tenant, TenantPolicy, User};

/// Sends the customer to Midtrans' payment page.
pub async fn store(
    Authenticated(user): Authenticated<User>,
    tenant: Tenant,
    Params(params): Params<InvoiceParam>,
) -> laravel::Result<HttpResponse> {
    user.authorize(TenantPolicy::manage, &tenant).await?;
    let invoice = invoices::find(&tenant, &params.invoice).await?;

    inertia::location(billing::payment_page(&tenant, &user, invoice, None).await?)
}
