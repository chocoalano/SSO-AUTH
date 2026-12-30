use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::validation::invalid;
use serde::Deserialize;

use super::{agreed, domain_from, order_row, shop};
use crate::actions::panda_orders::{self, Purchase};
use crate::http::handlers::tenants::shell;
use crate::models::{Edition, InvoiceStatus, PandaOrder, PandaOrderPolicy, User};

#[derive(Deserialize)]
pub struct OrderParam {
    pub order: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct PurchaseForm {
    edition: Option<Edition>,
    /// Can be left for later; the key is refused in production until it is there.
    domain: Option<String>,
    #[validate(
        required.message("Tulis nama orang atau perusahaan pemegang lisensinya."),
        max_length(200).message("Nama paling banyak :max karakter.")
    )]
    holder_name: String,
    months: Option<i64>,
    accepted: Option<bool>,
    terms: Option<u64>,
}

/// Midtrans adds this to the address it sends the buyer back to.
#[laravel::query]
pub struct Return {
    order_id: Option<String>,
}

pub async fn create(Authenticated(user): Authenticated<User>) -> laravel::Result<Page> {
    Ok(inertia::render(
        "panda/NewOrder",
        props! {
            console => shell(&user, None).await?,
            shop => shop().await?,
            holderName => user.name,
        },
    ))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Valid(form): Valid<PurchaseForm>,
) -> laravel::Result<Redirect> {
    let Some(edition) = form.edition else {
        invalid!(edition => "Pilih varian lisensinya.");
    };
    let domain = domain_from(form.domain.as_deref())?;
    let terms = agreed(form.accepted, form.terms).await?;
    let wanted = Purchase {
        edition,
        domain,
        name: form.holder_name,
        months: form.months.unwrap_or_default(),
    };
    let order = panda_orders::purchase(&user, wanted, &terms).await?;

    Ok(Redirect::to(panda_orders::page_of(&order)))
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    Params(params): Params<OrderParam>,
    Query(back): Query<Return>,
) -> laravel::Result<Page> {
    let mut order = find(&user, &params.order).await?;

    // The buyer is back from paying: ask at once instead of waiting for the notification.
    if back.order_id.is_some() && order.status != InvoiceStatus::Paid {
        let limit = rate_limit::attempt(&format!("panda-return:{}", order.id), Limit::per_minute(10)).await?;
        if limit.is_ok() && panda_orders::sync(&order).await.is_ok() {
            order = find(&user, &params.order).await?;
        }
    }

    Ok(inertia::render(
        "panda/Order",
        props! {
            console => shell(&user, None).await?,
            shop => shop().await?,
            order => order_row(&order),
        },
    ))
}

/// One of this person's orders, or a `404`.
pub async fn find(user: &User, number: &str) -> laravel::Result<PandaOrder> {
    let order = PandaOrder::first_where(PandaOrder::number.eq(number))
        .await?
        .or_abort(404)?;
    user.authorize(PandaOrderPolicy::manage, &order).await?;

    Ok(order)
}
