use laravel::prelude::*;

use crate::actions::billing;
use crate::models::Invoice;

#[laravel::input]
#[validate(anyone)]
pub struct Notification {
    #[validate(required, max_length(50))]
    order_id: String,
}

/// Midtrans says something happened to an order. Only the order ID is read; what happened is asked
/// of Midtrans itself, so a forged notification changes nothing.
pub async fn store(Valid(notification): Valid<Notification>) -> laravel::Result<&'static str> {
    // Midtrans retries failures, and its test notifications name orders we never made.
    if let Some(invoice) = Invoice::first_where(Invoice::number.eq(&notification.order_id)).await? {
        billing::sync(&invoice).await?;
    }

    Ok("OK")
}
