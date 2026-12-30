use laravel::prelude::*;

use super::orders::{self, OrderParam};
use crate::actions::panda_orders;
use crate::models::{InvoiceStatus, User};

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Params(params): Params<OrderParam>,
) -> laravel::Result<Redirect> {
    let order = orders::find(&user, &params.order).await?;
    panda_orders::sync(&order).await?;

    let order = orders::find(&user, &params.order).await?;
    let message = match order.status {
        _ if order.open_review().is_some() => "Pembayaran diterima dan sedang kami periksa.",
        InvoiceStatus::Paid => "Pembayaran diterima.",
        InvoiceStatus::Pending => "Belum ada pembayaran yang tercatat.",
        _ => "Status tagihan diperbarui.",
    };

    Ok(Redirect::back().with("status", message))
}
