//! The Midtrans calls billing needs: opening a Snap payment page, asking how a payment went, and
//! calling off an order.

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

/// How a payment stands, as far as an order is concerned.
#[derive(Debug, PartialEq)]
pub enum Outcome {
    /// The customer hasn't chosen how to pay yet.
    NotStarted,
    Waiting,
    Paid {
        method: Option<String>,
    },
    Expired,
    Failed,
    /// Money went back after it was paid: `amount` rupiah so far, as far as Midtrans says how much.
    Reversed {
        in_full: bool,
        amount: Option<i64>,
    },
    /// Midtrans knows the order for another amount or another merchant.
    Mismatched {
        is_paid: bool,
    },
}

/// Opens a Snap transaction and returns the address of Midtrans' payment page for it.
pub async fn open_payment_page(transaction: Value) -> Result<String, MidtransError> {
    let response = client::post(format!("{}/snap/v1/transactions", snap()))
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

/// How the payment of an order over `amount` rupiah went, asked of Midtrans itself so that nothing a
/// browser or a notification says is taken on trust.
pub async fn outcome(order_id: &str, amount: i64) -> Result<Outcome, MidtransError> {
    let Some(answer) = status(order_id).await? else {
        return Ok(Outcome::NotStarted);
    };
    let status = answer["transaction_status"].as_str().unwrap_or_default();
    let is_paid = matches!(status, "settlement" | "capture")
        && answer["fraud_status"].as_str().is_none_or(|fraud| fraud == "accept");
    if !is_about(&answer, amount) {
        return Ok(Outcome::Mismatched { is_paid });
    }

    Ok(match status {
        _ if is_paid => Outcome::Paid {
            method: answer["payment_type"].as_str().map(str::to_owned),
        },
        "expire" => Outcome::Expired,
        "deny" | "cancel" | "failure" => Outcome::Failed,
        "refund" | "chargeback" => Outcome::Reversed {
            in_full: true,
            amount: None,
        },
        "partial_refund" | "partial_chargeback" => Outcome::Reversed {
            in_full: false,
            amount: rupiah_in(&answer["refund_amount"]),
        },
        _ => Outcome::Waiting,
    })
}

fn is_about(answer: &Value, amount: i64) -> bool {
    let is_ours = match (merchant(), answer["merchant_id"].as_str()) {
        (Some(expected), Some(actual)) => expected == actual,
        _ => true,
    };

    rupiah_in(&answer["gross_amount"]) == Some(amount) && is_ours
}

/// An amount as Midtrans writes it, such as `"12000.00"`.
fn rupiah_in(amount: &Value) -> Option<i64> {
    amount.as_str()?.split('.').next()?.parse().ok()
}

/// Stops an unpaid order from being paid: closes its payment page, and the payment itself for a
/// customer who has already chosen how to pay. Usually only one of the two is there to be closed.
pub async fn call_off(order_id: &str, payment_page: &str) -> Result<(), MidtransError> {
    let token = payment_page
        .split(['?', '#'])
        .next()
        .and_then(|address| address.trim_end_matches('/').rsplit('/').next())
        .unwrap_or_default();
    let page = close(format!("{}/snap/v1/transactions/{token}/cancel", snap())).await;
    let payment = close(format!("{}/v2/{order_id}/expire", api())).await;

    page.or(payment)
}

async fn close(address: String) -> Result<(), MidtransError> {
    let response = client::post(address)
        .basic_auth(server_key()?, "")
        .accept_json()
        .await
        .map_err(|error| MidtransError::Unreachable(error.to_string()))?;
    let answer: Value = response.json().unwrap_or_default();
    // Refusals can come as a success with another code inside. 407 is how it says that it has expired.
    let is_closed = match answer["status_code"].as_str() {
        Some(code) => matches!(code, "200" | "407"),
        None => response.successful(),
    };

    if is_closed {
        Ok(())
    } else {
        Err(MidtransError::Refused(response.status().as_u16()))
    }
}

/// What Midtrans knows about an order, or `None` when the customer hasn't chosen how to pay yet.
async fn status(order_id: &str) -> Result<Option<Value>, MidtransError> {
    let response = client::get(format!("{}/v2/{order_id}/status", api()))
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

fn snap() -> &'static str {
    if is_production() {
        "https://app.midtrans.com"
    } else {
        "https://app.sandbox.midtrans.com"
    }
}

fn api() -> &'static str {
    if is_production() {
        "https://api.midtrans.com"
    } else {
        "https://api.sandbox.midtrans.com"
    }
}

fn server_key() -> Result<String, MidtransError> {
    settings().server_key.ok_or(MidtransError::NotConfigured)
}

fn settings() -> Midtrans {
    laravel::config().section::<Midtrans>().clone()
}
