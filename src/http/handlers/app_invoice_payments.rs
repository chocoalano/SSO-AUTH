//! Opens the payment page for an application's invoice.

use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};
use serde::Deserialize;
use serde_json::json;
use url::Url;

use crate::actions::{billing, oauth};
use crate::http::handlers::app_access::error;
use crate::http::handlers::app_billing::uncached;
use crate::http::handlers::app_invoices::payer;
use crate::models::OauthClient;

#[derive(Deserialize)]
pub struct InvoiceRef {
    pub tenant: String,
    pub invoice: String,
}

#[laravel::input]
#[validate(anyone)]
pub struct Payment {
    actor_token: Option<String>,
    /// Where the payment page sends the customer back to. Kept with the invoice, so it has to fit
    /// there before the one payment page is asked for...
    #[validate(max_length(1024).message("Alamat kembali paling banyak :max karakter."))]
    return_url: String,
}

pub async fn store(Params(params): Params<InvoiceRef>, form: ValidRequest<Payment>) -> laravel::Result<Response> {
    let authorization = form.request().header("authorization");
    let asked = payer(&params.tenant, authorization, form.actor_token.as_deref()).await?;
    let (client, tenant, app, user) = match asked {
        Ok(asked) => asked,
        Err(refusal) => return Ok(refusal),
    };
    let Some((invoice, _)) = billing::invoice_of(tenant.id, &app.code, &params.invoice).await? else {
        return Ok(not_found());
    };
    if !is_the_clients_own(&client, &form.return_url) {
        invalid!(return_url => "Alamat kembali harus berada di aplikasi Anda.");
    }

    let url = billing::payment_page(&tenant, &user, invoice, Some(&form.return_url)).await?;

    Ok(uncached(json!({ "url": url })))
}

pub fn not_found() -> Response {
    error(404, "not_found", "Tagihan tidak ditemukan.")
}

/// On the same scheme, host, and port as somewhere the client already sends people back to.
fn is_the_clients_own(client: &OauthClient, address: &str) -> bool {
    let Ok(url) = Url::parse(address) else {
        return false;
    };

    oauth::is_safe_redirect_uri(address)
        && client
            .redirect_uris
            .lines()
            .filter_map(|allowed| Url::parse(allowed).ok())
            .any(|allowed| allowed.origin() == url.origin())
}
