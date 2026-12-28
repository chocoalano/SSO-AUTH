//! The invoices of one application, asked for by the application on a payer's behalf.

use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::validation::ValidRequest;
use serde_json::{Value, json};

use crate::actions::billing;
use crate::http::handlers::app_billing::{self, seconds, uncached};
use crate::models::{BusinessApp, Invoice, InvoiceLine, OauthClient, Tenant, User};

#[laravel::input]
#[validate(anyone)]
pub struct ByPayer {
    pub actor_token: Option<String>,
}

#[laravel::input]
#[validate(anyone)]
pub struct Renewal {
    actor_token: Option<String>,
    months: i64,
}

pub async fn index(Params(tenant): Params<String>, form: ValidRequest<ByPayer>) -> laravel::Result<Response> {
    let authorization = form.request().header("authorization");
    let asked = payer(&tenant, authorization, form.actor_token.as_deref()).await?;
    let (_, tenant, app, _) = match asked {
        Ok(asked) => asked,
        Err(refusal) => return Ok(refusal),
    };
    let invoices: Vec<Value> = billing::invoices_of(tenant.id, &app.code)
        .await?
        .iter()
        .map(|(invoice, lines)| described(invoice, lines))
        .collect();

    Ok(uncached(json!({ "invoices": invoices })))
}

pub async fn store(Params(tenant): Params<String>, form: ValidRequest<Renewal>) -> laravel::Result<Response> {
    let authorization = form.request().header("authorization");
    let asked = payer(&tenant, authorization, form.actor_token.as_deref()).await?;
    let (_, tenant, app, user) = match asked {
        Ok(asked) => asked,
        Err(refusal) => return Ok(refusal),
    };
    let invoice = billing::renewal_invoice(&tenant, &user, &app.code, form.months).await?;
    let lines = billing::lines_of(&invoice).await?;

    Ok(uncached(described(&invoice, &lines)).with_status(201))
}

/// The application and the person paying through it, both checked and within their limit.
pub async fn payer(
    tenant: &str,
    authorization: Option<&str>,
    actor_token: Option<&str>,
) -> laravel::Result<Result<(OauthClient, Tenant, BusinessApp, User), Response>> {
    let (client, tenant, app) = match app_billing::caller(tenant, authorization).await? {
        Ok(caller) => caller,
        Err(refusal) => return Ok(Err(refusal)),
    };
    rate_limit::attempt(&format!("app-billing-write:{}", client.id), Limit::per_minute(60)).await??;

    Ok(match app_billing::actor(&client, &tenant, actor_token).await? {
        Ok(user) => Ok((client, tenant, app, user)),
        Err(refusal) => Err(refusal),
    })
}

pub fn described(invoice: &Invoice, lines: &[InvoiceLine]) -> Value {
    json!({
        "number": invoice.number,
        "status": invoice.status,
        "months": invoice.months,
        "amount": invoice.amount,
        "created_at": seconds(invoice.created_at),
        "paid_at": invoice.paid_at.map(seconds),
        "lines": lines
            .iter()
            .map(|line| json!({ "app": line.app_code, "monthly_amount": line.monthly_amount }))
            .collect::<Vec<_>>(),
    })
}
