//! A second person's agreement to one named operation on one tenant with one set of parameters.
//!
//! The requester asks, with the same checks an order gets; another person of the team, read again
//! from the database at the moment they click, agrees after seeing the hash of the exact parameters or
//! turns it down with a reason. Nothing is signed here: the agreement only exists, for four hours and
//! for one use, and the requester presses "Jalankan" themselves later.

use laravel::db::Json;
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::invalid;

use super::alerts;
use super::operation_catalog::params_sha256;
use super::operation_runner;
use super::operation_token::{self, Approval, OperationRequest, Refusal};
use super::session::current_operator;
use crate::models::{
    ApprovalStatus, AuditEvent, SupportOperation, SupportOperationApproval, SupportRole, Tenant, User,
};

/// How long a request lasts from the moment it is made, waiting and waiting to be used together.
pub const LIFETIME_HOURS: i64 = 4;
const LONGEST_REASON: usize = 1_000;
/// How many requests a tenant's page lists.
const LISTED: u64 = 20;
/// How many requests an approver's queue lists.
const QUEUED: u64 = 100;

/// Why a request was not made, decided or carried out, for a reason the person can act on. None of
/// them quotes a parameter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApprovalRefusal {
    NotAnApprover,
    SameAsRequester,
    NotTheRequester,
    Expired,
    AlreadyDecided,
    NotApproved,
    HashChanged,
    TenantNotReady,
    /// The order that was to be signed was refused, for the reason the order gives.
    Order(Refusal),
}

impl ApprovalRefusal {
    pub fn message(self) -> &'static str {
        match self {
            Self::NotAnApprover => "Hanya penyetuju dukungan yang boleh memutuskan permintaan persetujuan.",
            Self::SameAsRequester => "Permintaan tidak boleh diputuskan oleh orang yang mengajukannya.",
            Self::NotTheRequester => "Hanya pemohon yang boleh menjalankan atau membatalkan permintaan ini.",
            Self::Expired => "Permintaan persetujuan sudah kedaluwarsa. Ajukan ulang bila masih perlu.",
            Self::AlreadyDecided => "Permintaan ini sudah diputuskan, dibatalkan, atau tidak bisa diputuskan lagi.",
            Self::NotApproved => "Permintaan ini belum disetujui, atau sudah tidak bisa dijalankan.",
            Self::HashChanged => {
                "Parameter permintaan berbeda dari yang Anda lihat. Buka permintaan ini lagi dan periksa yang terbaru."
            }
            Self::TenantNotReady => Refusal::TenantNotReady.message(),
            Self::Order(refusal) => refusal.message(),
        }
    }
}

/// Asks for a second person's agreement. The request is read as an order is (who asks, the ticket, the
/// reason, the operation and its parameters), only for an operation that needs one, and only for a
/// tenant that could be called; nothing is written until all of that holds.
pub async fn request(
    operator: &User,
    tenant: &Tenant,
    request: &OperationRequest,
) -> laravel::Result<Result<SupportOperationApproval, ApprovalRefusal>> {
    let order = operation_token::prepare(operator, request).await?;
    if !order.spec.approval {
        invalid!(operation => "Operasi ini tidak butuh persetujuan; jalankan langsung.");
    }
    let tenant = Tenant::find_or_fail(tenant.id).await?;
    if !operation_token::is_ready(&tenant).await? {
        return Ok(Err(ApprovalRefusal::TenantNotReady));
    }
    if operation_token::hrms_client().await?.is_none() {
        return Ok(Err(ApprovalRefusal::Order(Refusal::NoApplicationAddress)));
    }

    let asked = create!(SupportOperationApproval {
        tenant_id: tenant.id,
        requester_id: order.operator.id,
        operation: order.spec.name,
        params: Json(order.params.clone()),
        params_sha256: order.params_sha256.clone(),
        ticket: order.ticket,
        reason: order.reason,
        risk: order.spec.risk,
        status: ApprovalStatus::Pending,
        expires_at: laravel::now().plus(LIFETIME_HOURS.hours()).timestamp(),
    })
    .await?;
    alerts::approval_requested(&asked).await;

    Ok(Ok(asked))
}

/// Agrees to a request, having seen the hash of its parameters. Of two people agreeing at once, one is
/// told it was decided already.
pub async fn approve(
    id: u64,
    approver: &User,
    seen_hash: &str,
) -> laravel::Result<Result<SupportOperationApproval, ApprovalRefusal>> {
    let Some(approver) = approver_now(approver.id).await? else {
        return Ok(Err(ApprovalRefusal::NotAnApprover));
    };
    let mut request = SupportOperationApproval::find_or_fail(id).await?;
    if request.requester_id == approver.id {
        return Ok(Err(ApprovalRefusal::SameAsRequester));
    }
    if let Err(refusal) = decidable(&mut request).await? {
        return Ok(Err(refusal));
    }
    // What the person saw has to be what the row holds, and the row has to be what it says it is.
    if seen_hash != request.params_sha256 || params_sha256(&request.params.0) != request.params_sha256 {
        return Ok(Err(ApprovalRefusal::HashChanged));
    }

    request.approver_id = Some(approver.id);
    request.decided_at = Some(laravel::now().timestamp());
    if !request
        .advance(ApprovalStatus::Pending, ApprovalStatus::Approved)
        .await?
    {
        return Ok(Err(ApprovalRefusal::AlreadyDecided));
    }

    Ok(Ok(request))
}

/// Turns a request down, for a reason, for good.
pub async fn reject(
    id: u64,
    approver: &User,
    reason: &str,
) -> laravel::Result<Result<SupportOperationApproval, ApprovalRefusal>> {
    let reason = reason.trim();
    if reason.is_empty() || reason.chars().count() > LONGEST_REASON {
        invalid!(reason => "Tulis alasan penolakan, paling banyak 1.000 karakter.");
    }
    let Some(approver) = approver_now(approver.id).await? else {
        return Ok(Err(ApprovalRefusal::NotAnApprover));
    };
    let mut request = SupportOperationApproval::find_or_fail(id).await?;
    if request.requester_id == approver.id {
        return Ok(Err(ApprovalRefusal::SameAsRequester));
    }
    if let Err(refusal) = decidable(&mut request).await? {
        return Ok(Err(refusal));
    }

    request.approver_id = Some(approver.id);
    request.decided_at = Some(laravel::now().timestamp());
    request.decision_note = Some(reason.to_owned());
    if !request
        .advance(ApprovalStatus::Pending, ApprovalStatus::Rejected)
        .await?
    {
        return Ok(Err(ApprovalRefusal::AlreadyDecided));
    }

    Ok(Ok(request))
}

/// Takes a request back, for whoever asked, as long as it has not been used.
pub async fn cancel(id: u64, requester: &User) -> laravel::Result<bool> {
    let Some(mut request) = SupportOperationApproval::find(id).await? else {
        return Ok(false);
    };
    if request.requester_id != requester.id {
        return Ok(false);
    }

    // An order that was signed for it went out already, whatever was marked of it.
    if order_signed(&request).await? {
        spend(&mut request).await?;

        return Ok(false);
    }
    for from in [ApprovalStatus::Pending, ApprovalStatus::Approved] {
        if request.status == from && request.advance(from, ApprovalStatus::Cancelled).await? {
            return Ok(true);
        }
    }

    Ok(false)
}

/// Marks as expired every request whose time has run out before it was used.
pub async fn expire_due() -> laravel::Result<usize> {
    let due = SupportOperationApproval::query()
        .filter(
            SupportOperationApproval::expires_at.le(laravel::now().timestamp())
                & SupportOperationApproval::status.is_in([ApprovalStatus::Pending, ApprovalStatus::Approved]),
        )
        .get()
        .await?;
    let mut expired = 0;

    for mut request in due {
        if expire(&mut request).await? {
            expired += 1;
        }
    }

    Ok(expired)
}

/// Runs an agreed request: the requester, who is there and has just proved themselves, confirms for the
/// last time and the order is signed and sent. The request holds everything; nothing is taken from the
/// caller but who they are. The agreement is spent when the order is signed, whatever comes of the
/// call, and never before: an approver or a tenant that stopped being fit leaves it as it was.
pub async fn carry_out(id: u64, requester: &User) -> laravel::Result<Result<SupportOperation, ApprovalRefusal>> {
    let mut request = SupportOperationApproval::find_or_fail(id).await?;
    if request.requester_id != requester.id {
        return Ok(Err(ApprovalRefusal::NotTheRequester));
    }
    match request.status {
        ApprovalStatus::Approved => {}
        ApprovalStatus::Used => return Ok(Err(ApprovalRefusal::Order(Refusal::ApprovalAlreadyUsed))),
        ApprovalStatus::Expired => return Ok(Err(ApprovalRefusal::Expired)),
        _ => return Ok(Err(ApprovalRefusal::NotApproved)),
    }
    if request.is_stale() {
        expire(&mut request).await?;

        return Ok(Err(if request.status == ApprovalStatus::Used {
            ApprovalRefusal::Order(Refusal::ApprovalAlreadyUsed)
        } else {
            ApprovalRefusal::Expired
        }));
    }
    if params_sha256(&request.params.0) != request.params_sha256 {
        return Ok(Err(ApprovalRefusal::HashChanged));
    }

    let tenant = Tenant::find_or_fail(request.tenant_id).await?;
    let order = OperationRequest {
        operation: request.operation.clone(),
        ticket: request.ticket.clone(),
        reason: request.reason.clone(),
        params: request.params.0.clone(),
    };
    let Some(approval) = Approval::of(&request) else {
        return Ok(Err(ApprovalRefusal::NotApproved));
    };
    let outcome = operation_runner::run_with(requester, &tenant, &order, Some(approval)).await?;

    match outcome {
        Ok(run) => {
            // The call is made and its row is kept; failing to mark the request is put right by the
            // next click, and is no reason to hide how the call went.
            if let Err(error) = spend(&mut request).await {
                laravel::report(error);
            }

            Ok(Ok(run))
        }
        // An order was signed for this agreement already and the process went down before it was
        // marked: the mark is put right, and no second order is signed.
        Err(Refusal::ApprovalAlreadyUsed) => {
            spend(&mut request).await?;

            Ok(Err(ApprovalRefusal::Order(Refusal::ApprovalAlreadyUsed)))
        }
        Err(refusal) => Ok(Err(ApprovalRefusal::Order(refusal))),
    }
}

/// Whether an order was signed on this agreement, which the row of `support_operations` says.
async fn order_signed(request: &SupportOperationApproval) -> laravel::Result<bool> {
    SupportOperation::query()
        .filter(SupportOperation::approval_id.eq(request.id))
        .exists()
        .await
}

/// Marks an agreed request as used, if nobody did already.
async fn spend(request: &mut SupportOperationApproval) -> laravel::Result<()> {
    request.used_at = Some(laravel::now().timestamp());
    request.advance(ApprovalStatus::Approved, ApprovalStatus::Used).await?;

    Ok(())
}

/// The last requests made for one tenant, newest first.
pub async fn for_tenant(tenant: &Tenant) -> laravel::Result<Vec<SupportOperationApproval>> {
    SupportOperationApproval::query()
        .filter(SupportOperationApproval::tenant_id.eq(tenant.id))
        .order_by(SupportOperationApproval::id.desc())
        .limit(LISTED)
        .get()
        .await
}

/// What waits for a decision from this person: someone else's, still pending and in time, oldest first.
pub async fn waiting_for(approver: &User) -> laravel::Result<Vec<SupportOperationApproval>> {
    SupportOperationApproval::query()
        .filter(
            SupportOperationApproval::status.eq(ApprovalStatus::Pending)
                & SupportOperationApproval::requester_id.ne(approver.id)
                & SupportOperationApproval::expires_at.gt(laravel::now().timestamp()),
        )
        .order_by(SupportOperationApproval::id.asc())
        .limit(QUEUED)
        .get()
        .await
}

/// The person as the database says they are now, if they may decide about a request.
async fn approver_now(id: u64) -> laravel::Result<Option<User>> {
    Ok(current_operator(id).await?.filter(|user| {
        user.support_role
            .is_some_and(|role| role.at_least(SupportRole::Approver))
    }))
}

/// Why a request cannot be decided about now, if it cannot. One that ran out is marked on the spot.
async fn decidable(request: &mut SupportOperationApproval) -> laravel::Result<Result<(), ApprovalRefusal>> {
    match request.status {
        ApprovalStatus::Pending => {}
        ApprovalStatus::Expired => return Ok(Err(ApprovalRefusal::Expired)),
        _ => return Ok(Err(ApprovalRefusal::AlreadyDecided)),
    }
    if request.is_stale() {
        expire(request).await?;

        return Ok(Err(ApprovalRefusal::Expired));
    }

    Ok(Ok(()))
}

pub(super) async fn expire(request: &mut SupportOperationApproval) -> laravel::Result<bool> {
    // Time ran out after an order was signed for it: it was used, and is marked so.
    if request.status == ApprovalStatus::Approved && order_signed(request).await? {
        spend(request).await?;

        return Ok(false);
    }
    let from = request.status;
    if !from.can_move_to(ApprovalStatus::Expired) || !request.advance(from, ApprovalStatus::Expired).await? {
        return Ok(false);
    }
    if let Some(tenant) = Tenant::find(request.tenant_id).await? {
        AuditEvent::record_system(
            &tenant,
            "support_operation_approval_expired",
            format!("{} ({})", request.operation, request.ticket),
        )
        .await?;
    }

    Ok(true)
}
