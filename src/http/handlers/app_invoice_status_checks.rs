//! Asks the payment provider how an application's invoice stands.

use laravel::prelude::*;
use laravel::validation::ValidRequest;

use crate::actions::billing;
use crate::http::handlers::app_billing::uncached;
use crate::http::handlers::app_invoice_payments::{InvoiceRef, not_found};
use crate::http::handlers::app_invoices::{ByPayer, described, payer};

pub async fn store(Params(params): Params<InvoiceRef>, form: ValidRequest<ByPayer>) -> laravel::Result<Response> {
    let authorization = form.request().header("authorization");
    let asked = payer(&params.tenant, authorization, form.actor_token.as_deref()).await?;
    let (_, tenant, app, _) = match asked {
        Ok(asked) => asked,
        Err(refusal) => return Ok(refusal),
    };
    let Some((invoice, _)) = billing::invoice_of(tenant.id, &app.code, &params.invoice).await? else {
        return Ok(not_found());
    };

    billing::sync(&invoice).await?;

    match billing::invoice_of(tenant.id, &app.code, &params.invoice).await? {
        Some((invoice, lines)) => Ok(uncached(described(&invoice, &lines))),
        None => Ok(not_found()),
    }
}
