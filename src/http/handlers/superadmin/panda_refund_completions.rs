use laravel::prelude::*;

use crate::actions::panda_refunds;
use crate::http::handlers::superadmin::panda_licenses::open_refund;
use crate::models::{AuditEvent, PandaLicense, User};

#[laravel::input]
#[validate(authenticated)]
pub struct Completion {
    /// Only read when the buyer isn't owed all of it.
    amount: Option<i64>,
    #[validate(
        required.message("Tulis alasannya."),
        min_length(5).message("Alasan paling sedikit :min karakter."),
        max_length(255).message("Alasan paling banyak :max karakter.")
    )]
    reason: String,
}

/// The money has been sent, which ends the license.
pub async fn store(
    Authenticated(admin): Authenticated<User>,
    panda_license: PandaLicense,
    Valid(form): Valid<Completion>,
) -> laravel::Result<Redirect> {
    let (refund, target) = open_refund(&panda_license).await?;
    panda_refunds::complete(&refund, form.amount).await?;
    AuditEvent::record_admin(&admin, None, "admin_panda_refund_completed", target, &form.reason).await?;

    Ok(Redirect::back().with("status", "Refund selesai dan key dicabut."))
}
