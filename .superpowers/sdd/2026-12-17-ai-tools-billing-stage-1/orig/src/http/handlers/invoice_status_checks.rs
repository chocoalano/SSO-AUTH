use laravel::prelude::*;

use crate::actions::billing;
use crate::http::handlers::invoices::{self, InvoiceParam};
use crate::models::{InvoiceStatus, Tenant, TenantPolicy, User};

pub async fn store(
    Authenticated(user): Authenticated<User>,
    tenant: Tenant,
    Params(params): Params<InvoiceParam>,
) -> laravel::Result<Redirect> {
    user.authorize(TenantPolicy::manage, &tenant).await?;
    let invoice = invoices::find(&tenant, &params.invoice).await?;

    billing::sync(&invoice).await?;

    let message = match invoices::find(&tenant, &params.invoice).await?.status {
        InvoiceStatus::Paid => "Pembayaran diterima.",
        InvoiceStatus::Pending => "Belum ada pembayaran yang tercatat.",
        _ => "Status tagihan diperbarui.",
    };

    Ok(Redirect::back().with("status", message))
}
