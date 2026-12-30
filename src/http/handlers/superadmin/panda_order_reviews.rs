use laravel::prelude::*;
use laravel::validation::invalid;

use crate::actions::panda_orders::{self, Resolution};
use crate::http::handlers::panda::orders::OrderParam;
use crate::models::{AuditEvent, PandaOrder, User};

#[laravel::input]
#[validate(authenticated)]
pub struct Outcome {
    resolution: Option<Resolution>,
    /// Where the money went, for a payment that never got a license.
    license: Option<u64>,
    #[validate(
        required.message("Tulis alasannya."),
        min_length(5).message("Alasan paling sedikit :min karakter."),
        max_length(255).message("Alasan paling banyak :max karakter.")
    )]
    reason: String,
}

/// Says what was done about a payment that couldn't be applied by itself.
pub async fn store(
    Authenticated(admin): Authenticated<User>,
    Params(params): Params<OrderParam>,
    Valid(form): Valid<Outcome>,
) -> laravel::Result<Redirect> {
    let order = PandaOrder::first_where(PandaOrder::number.eq(&params.order))
        .await?
        .or_abort(404)?;
    let Some(resolution) = form.resolution else {
        invalid!(resolution => "Pilih apa yang sudah dilakukan.");
    };

    let order = panda_orders::resolve(&order, resolution, form.license).await?;
    let action = match resolution {
        Resolution::Handled => "admin_panda_order_handled",
        Resolution::Returned => "admin_panda_order_returned",
    };
    AuditEvent::record_admin(&admin, None, action, panda_orders::target(&order), &form.reason).await?;

    Ok(Redirect::back().with("status", "Tinjauan ditutup."))
}
