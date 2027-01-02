//! A second person's decision about a request: to agree to the parameters they were shown, or to turn
//! the request down with a reason.

use laravel::prelude::*;
use laravel::validation::invalid;

use crate::http::handlers::superadmin::support_operation_approvals::{address, said};
use crate::models::{AuditEvent, SupportOperationApproval, Tenant, User};
use crate::tenancy::support::operation_approvals::{self, ApprovalRefusal};

#[laravel::input]
#[validate(authenticated)]
pub struct Decision {
    #[validate(required.message("Pilih menyetujui atau menolak."))]
    pub decision: String,
    /// The hash of the parameters the person saw, which an approval must carry.
    pub seen_hash: Option<String>,
    pub reason: Option<String>,
}

pub async fn store(
    Authenticated(approver): Authenticated<User>,
    support_operation_approval: SupportOperationApproval,
    Valid(input): Valid<Decision>,
) -> laravel::Result<Redirect> {
    let id = support_operation_approval.id;
    let outcome = match input.decision.as_str() {
        "approve" => {
            let Some(seen) = input.seen_hash.as_deref().filter(|seen| !seen.is_empty()) else {
                invalid!(seen_hash => "Parameter yang Anda lihat tidak ikut terkirim. Muat ulang halaman.");
            };
            operation_approvals::approve(id, &approver, seen).await?
        }
        "reject" => operation_approvals::reject(id, &approver, input.reason.as_deref().unwrap_or_default()).await?,
        _ => invalid!(decision => "Keputusan tidak dikenal."),
    };

    let decided = match outcome {
        Ok(decided) => decided,
        Err(ApprovalRefusal::NotAnApprover | ApprovalRefusal::SameAsRequester) => return Err(laravel::abort(403)),
        Err(ApprovalRefusal::HashChanged) => invalid!(seen_hash => ApprovalRefusal::HashChanged.message()),
        Err(refusal) => invalid!(decision => refusal.message()),
    };
    let approved = input.decision == "approve";
    let tenant = Tenant::find_or_fail(decided.tenant_id).await?;
    AuditEvent::record_admin(
        &approver,
        Some(&tenant),
        if approved {
            "admin_support_operation_approval_approved"
        } else {
            "admin_support_operation_approval_rejected"
        },
        format!("{} ({})", decided.operation, decided.ticket),
        &format!(
            "Permintaan persetujuan #{} {}{}",
            decided.id,
            if approved { "disetujui" } else { "ditolak" },
            said(input.reason.as_deref())
        ),
    )
    .await?;

    Ok(Redirect::to(address(&decided)).with(
        "status",
        if approved {
            "Disetujui. Pemohon dapat menjalankan operasinya sekarang."
        } else {
            "Permintaan ditolak."
        },
    ))
}
