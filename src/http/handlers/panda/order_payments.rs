use laravel::inertia::{self, HttpResponse};
use laravel::prelude::*;

use super::orders::{self, OrderParam};
use crate::actions::panda_orders;
use crate::models::User;

/// Sends the buyer to Midtrans' payment page.
pub async fn store(
    Authenticated(user): Authenticated<User>,
    Params(params): Params<OrderParam>,
) -> laravel::Result<HttpResponse> {
    let order = orders::find(&user, &params.order).await?;

    inertia::location(panda_orders::payment_page(order).await?)
}
