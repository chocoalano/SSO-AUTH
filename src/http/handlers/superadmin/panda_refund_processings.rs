use laravel::prelude::*;

use crate::actions::panda_refunds;
use crate::http::handlers::superadmin::Justification;
use crate::http::handlers::superadmin::panda_licenses::open_refund;
use crate::models::{AuditEvent, PandaLicense, User};

/// The operator is about to send the money, and gets to see where to.
pub async fn store(
    Authenticated(admin): Authenticated<User>,
    panda_license: PandaLicense,
    Valid(why): Valid<Justification>,
) -> laravel::Result<Redirect> {
    let (refund, target) = open_refund(&panda_license).await?;
    panda_refunds::begin(&refund).await?;
    AuditEvent::record_admin(&admin, None, "admin_panda_refund_started", target, &why.reason).await?;

    Ok(Redirect::back().with("status", "Refund diproses. Rekening tujuannya sekarang terlihat."))
}

/// Gives the request back to the buyer to correct the bank account. The reason is sent to them.
pub async fn destroy(
    Authenticated(admin): Authenticated<User>,
    panda_license: PandaLicense,
    Valid(why): Valid<Justification>,
) -> laravel::Result<Redirect> {
    let (refund, target) = open_refund(&panda_license).await?;
    panda_refunds::send_back(&refund, &why.reason).await?;
    AuditEvent::record_admin(&admin, None, "admin_panda_refund_sent_back", target, &why.reason).await?;

    Ok(Redirect::back().with("status", "Pembeli diminta membetulkan rekeningnya."))
}
