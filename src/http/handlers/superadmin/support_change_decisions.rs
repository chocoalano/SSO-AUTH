//! A second person's decision about a change: to approve the preview they were shown, or to turn
//! it down with a reason.

use laravel::prelude::*;
use laravel::validation::invalid;

use crate::models::{AuditEvent, SupportChangeRequest, Tenant, User};
use crate::tenancy::support::changes::{self, ChangeRefusal};

#[laravel::input]
#[validate(authenticated)]
pub struct Decision {
    #[validate(required.message("Pilih menyetujui atau menolak."))]
    pub decision: String,
    /// The hash of the preview the person saw, which an approval must carry.
    pub seen_hash: Option<String>,
    pub reason: Option<String>,
}

pub async fn store(
    Authenticated(approver): Authenticated<User>,
    support_change_request: SupportChangeRequest,
    Valid(input): Valid<Decision>,
) -> laravel::Result<Redirect> {
    let id = support_change_request.id;
    let outcome = match input.decision.as_str() {
        "approve" => {
            let Some(seen) = input.seen_hash.as_deref().filter(|seen| !seen.is_empty()) else {
                invalid!(seen_hash => "Pratinjau yang Anda lihat tidak ikut terkirim. Muat ulang halaman.");
            };
            changes::approve(id, &approver, seen).await?
        }
        "reject" => changes::reject(id, &approver, input.reason.as_deref().unwrap_or_default()).await?,
        _ => invalid!(decision => "Keputusan tidak dikenal."),
    };

    let decided = match outcome {
        Ok(decided) => decided,
        Err(ChangeRefusal::NotAnApprover) => return Err(laravel::abort(403)),
        Err(ChangeRefusal::HashChanged) => invalid!(seen_hash => ChangeRefusal::HashChanged.message()),
        Err(refusal) => invalid!(decision => refusal.message()),
    };
    let session = crate::models::SupportSession::find_or_fail(decided.session_id).await?;
    let tenant = Tenant::find_or_fail(session.tenant_id).await?;
    AuditEvent::record_admin(
        &approver,
        Some(&tenant),
        if input.decision == "approve" {
            "admin_support_change_approved"
        } else {
            "admin_support_change_rejected"
        },
        format!("{} ({})", session.ticket, decided.table_name),
        &format!("Usul perubahan {} pada {}", decided.kind.name(), decided.table_name),
    )
    .await?;

    Ok(Redirect::to(format!("/superadmin/support-changes/{id}")).with(
        "status",
        if input.decision == "approve" {
            "Disetujui. Perubahan dijalankan oleh proses latar belakang."
        } else {
            "Usul ditolak."
        },
    ))
}
