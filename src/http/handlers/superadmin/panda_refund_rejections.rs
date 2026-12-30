use laravel::prelude::*;

use crate::actions::panda_refunds;
use crate::http::handlers::superadmin::Justification;
use crate::http::handlers::superadmin::panda_licenses::open_refund;
use crate::models::{AuditEvent, PandaLicense, User};

/// Turns a request down. The reason is sent to the buyer.
pub async fn store(
    Authenticated(admin): Authenticated<User>,
    panda_license: PandaLicense,
    Valid(why): Valid<Justification>,
) -> laravel::Result<Redirect> {
    let (refund, target) = open_refund(&panda_license).await?;
    panda_refunds::reject(&refund, &why.reason).await?;
    AuditEvent::record_admin(&admin, None, "admin_panda_refund_rejected", target, &why.reason).await?;

    Ok(Redirect::back().with("status", "Refund ditolak dan pembeli dikabari."))
}
