//! The two Midtrans calls billing needs: opening a Snap payment page and asking how a payment went.

use laravel::http::client;
use serde_json::Value;

use crate::config::billing::Midtrans;

#[derive(Debug, thiserror::Error)]
pub enum MidtransError {
    #[error("MIDTRANS_SERVER_KEY is not set")]
    NotConfigured,
    #[error("couldn't reach Midtrans: {0}")]
    Unreachable(String),
    #[error("Midtrans answered HTTP {0}")]
    Refused(u16),
}

pub fn is_configured() -> bool {
    settings().server_key.is_some()
}

pub fn is_production() -> bool {
    settings().is_production
}

pub fn merchant() -> Option<String> {
    settings().merchant
}

/// Opens a Snap transaction and returns the address of Midtrans' payment page for it.
pub async fn open_payment_page(transaction: Value) -> Result<String, MidtransError> {
    let host = if is_production() {
        "https://app.midtrans.com"
    } else {
        "https://app.sandbox.midtrans.com"
    };
    let response = client::post(format!("{host}/snap/v1/transactions"))
        .basic_auth(server_key()?, "")
        .accept_json()
        .json(transaction)
        .await
        .map_err(|error| MidtransError::Unreachable(error.to_string()))?;
    let status = response.status().as_u16();

    response
        .json::<Value>()
        .ok()
        .and_then(|body| body["redirect_url"].as_str().map(str::to_owned))
        .filter(|url| response.successful() && url.starts_with("https://"))
        .ok_or(MidtransError::Refused(status))
}

/// What Midtrans knows about an order, or `None` when the customer hasn't chosen how to pay yet.
pub async fn status(order_id: &str) -> Result<Option<Value>, MidtransError> {
    let host = if is_production() {
        "https://api.midtrans.com"
    } else {
        "https://api.sandbox.midtrans.com"
    };
    let response = client::get(format!("{host}/v2/{order_id}/status"))
        .basic_auth(server_key()?, "")
        .accept_json()
        .await
        .map_err(|error| MidtransError::Unreachable(error.to_string()))?;
    let status = response.status().as_u16();
    let body: Value = response.json().unwrap_or_default();

    if status == 404 || body["status_code"] == "404" {
        return Ok(None);
    }
    if !response.successful() || body["transaction_status"].as_str().is_none() {
        return Err(MidtransError::Refused(status));
    }

    Ok(Some(body))
}

fn server_key() -> Result<String, MidtransError> {
    settings().server_key.ok_or(MidtransError::NotConfigured)
}

fn settings() -> Midtrans {
    laravel::config().section::<Midtrans>().clone()
}
