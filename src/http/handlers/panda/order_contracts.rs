use laravel::http::Download;
use laravel::prelude::*;

use super::orders::{self, OrderParam};
use crate::actions::panda_terms;
use crate::models::User;

/// The buyer's copy of what they agreed to.
pub async fn show(
    Authenticated(user): Authenticated<User>,
    Params(params): Params<OrderParam>,
) -> laravel::Result<Download> {
    let order = orders::find(&user, &params.order).await?;
    let contract = panda_terms::contract(&order).await?;

    Ok(Download::new(format!("kontrak-{}.html", order.number), contract))
}
