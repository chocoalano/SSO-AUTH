//! Requests for a second person's agreement to a named operation, and where the people who decide
//! about them find them. A request is seen by whoever asked for it and by the people who may decide
//! about it, and nobody else; to the rest it is as good as missing. The parameters are shown on the
//! request itself, to exactly those people, and nowhere in a list.

use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::invalid;
use serde_json::{Value, json};

use crate::http::handlers::superadmin::shell;
use crate::http::handlers::superadmin::support_operations::RunOperation;
use crate::models::{
    ApprovalStatus, AuditEvent, SupportOperation, SupportOperationApproval, SupportRole, Tenant, User,
};
use crate::tenancy::support::operation_approvals::{self, for_tenant, waiting_for};
use crate::tenancy::support::operation_catalog;

/// How many of their own requests a person's page lists.
const MINE: u64 = 20;

/// What waits for a decision from someone other than who asked (for the people who decide), and what
/// the person asked for themselves.
pub async fn index(Authenticated(user): Authenticated<User>, session: Session) -> laravel::Result<Page> {
    let approver = is_approver(&user);
    let waiting = if approver {
        waiting_for(&user).await?
    } else {
        Vec::new()
    };
    let mine = SupportOperationApproval::query()
        .filter(SupportOperationApproval::requester_id.eq(user.id))
        .order_by(SupportOperationApproval::id.desc())
        .limit(MINE)
        .get()
        .await?;

    Ok(inertia::render(
        "superadmin/SupportOperationApprovals",
        props! {
            admin => shell(&user, &session),
            approver => approver,
            queue => rows(&waiting, false).await?,
            mine => rows(&mine, false).await?,
        },
    ))
}

/// One request, with the parameters exactly as they will be carried out.
pub async fn show(
    Authenticated(user): Authenticated<User>,
    session: Session,
    support_operation_approval: SupportOperationApproval,
) -> laravel::Result<Page> {
    let request = support_operation_approval;
    laravel::abort_unless(may_see(&user, &request), 404)?;
    let live = !request.is_stale();
    let mine = request.requester_id == user.id;
    if !mine {
        let tenant = Tenant::find_or_fail(request.tenant_id).await?;
        AuditEvent::record_admin(
            &user,
            Some(&tenant),
            "admin_support_operation_approval_viewed",
            format!("{} ({})", request.operation, request.ticket),
            &format!("Permintaan persetujuan #{} dibaca", request.id),
        )
        .await?;
    }

    Ok(inertia::render(
        "superadmin/SupportOperationApprovals",
        props! {
            admin => shell(&user, &session),
            approval => row(&request, true).await?,
            can_decide => is_approver(&user) && !mine && request.status == ApprovalStatus::Pending && live,
            can_cancel => mine && matches!(request.status, ApprovalStatus::Pending | ApprovalStatus::Approved),
            can_run => mine && request.status == ApprovalStatus::Approved && live,
        },
    ))
}

/// Asks for the agreement of a second person, and opens the request.
pub async fn store(
    Authenticated(operator): Authenticated<User>,
    tenant: Tenant,
    Valid(input): Valid<RunOperation>,
) -> laravel::Result<Redirect> {
    let request = input.into_request();
    let asked = match operation_approvals::request(&operator, &tenant, &request).await? {
        Ok(asked) => asked,
        Err(refusal) => invalid!(operation => refusal.message()),
    };
    AuditEvent::record_admin(
        &operator,
        Some(&tenant),
        "admin_support_operation_approval_requested",
        format!("{} ({})", asked.operation, asked.ticket),
        &format!("Permintaan persetujuan #{}", asked.id),
    )
    .await?;

    Ok(Redirect::to(address(&asked)).with(
        "status",
        "Permintaan diajukan. Operasi baru berjalan setelah orang lain menyetujui dan Anda menekan Jalankan.",
    ))
}

#[laravel::input]
#[validate(authenticated)]
pub struct Cancel {
    pub reason: Option<String>,
}

/// The requester takes the request back.
pub async fn destroy(
    Authenticated(operator): Authenticated<User>,
    support_operation_approval: SupportOperationApproval,
    Valid(input): Valid<Cancel>,
) -> laravel::Result<Redirect> {
    let request = support_operation_approval;
    laravel::abort_unless(request.requester_id == operator.id, 404)?;
    if !operation_approvals::cancel(request.id, &operator).await? {
        invalid!(approval => "Permintaan ini sudah dipakai atau tidak bisa dibatalkan lagi.");
    }
    let tenant = Tenant::find_or_fail(request.tenant_id).await?;
    AuditEvent::record_admin(
        &operator,
        Some(&tenant),
        "admin_support_operation_approval_cancelled",
        format!("{} ({})", request.operation, request.ticket),
        &format!(
            "Permintaan persetujuan #{} dibatalkan oleh pemohon{}",
            request.id,
            said(input.reason.as_deref())
        ),
    )
    .await?;

    Ok(Redirect::to(address(&request)).with("status", "Permintaan dibatalkan."))
}

/// What the person wrote about why they did it, as the audit trail carries it: cut at a length the
/// trail keeps, and nothing when they wrote nothing.
pub fn said(reason: Option<&str>) -> String {
    match reason.map(str::trim).filter(|reason| !reason.is_empty()) {
        Some(reason) => format!(": {}", reason.chars().take(500).collect::<String>()),
        None => String::new(),
    }
}

pub fn is_approver(user: &User) -> bool {
    user.support_role
        .is_some_and(|role| role.at_least(SupportRole::Approver))
}

pub fn address(request: &SupportOperationApproval) -> String {
    format!("/superadmin/support-operation-approvals/{}", request.id)
}

fn may_see(user: &User, request: &SupportOperationApproval) -> bool {
    request.requester_id == user.id || is_approver(user)
}

/// What the tenant's page lists of the requests made for it: the last ones, and for the support team
/// only.
pub async fn props(viewer: &User, tenant: &Tenant) -> laravel::Result<Vec<Value>> {
    if !viewer.is_support() {
        return Ok(Vec::new());
    }

    rows(&for_tenant(tenant).await?, false).await
}

async fn rows(requests: &[SupportOperationApproval], detail: bool) -> laravel::Result<Vec<Value>> {
    let mut rows = Vec::with_capacity(requests.len());
    for request in requests {
        rows.push(row(request, detail).await?);
    }

    Ok(rows)
}

/// A request as the pages show it: what was asked and how far it has come, and with `detail` the
/// parameters as well, which are for the one request and not for a list.
async fn row(request: &SupportOperationApproval, detail: bool) -> laravel::Result<Value> {
    let tenant = Tenant::find(request.tenant_id).await?;
    let requester = User::find(request.requester_id).await?;
    let approver = match request.approver_id {
        Some(id) => User::find(id).await?,
        None => None,
    };
    let label = operation_catalog::find(&request.operation).map_or(request.operation.as_str(), |spec| spec.label);
    let mut row = json!({
        "id": request.id,
        "tenant": tenant.map(|tenant| json!({ "name": tenant.name, "slug": tenant.slug })),
        "operation": request.operation,
        "label": label,
        "ticket": request.ticket,
        "reason": request.reason,
        "requester": requester.map(|user| user.name),
        "approver": approver.map(|user| user.name),
        "risk": request.risk,
        "status": request.status,
        "decisionNote": request.decision_note,
        "expiresAt": request.expires_at,
        "decidedAt": request.decided_at,
        "usedAt": request.used_at,
        "createdAt": request.created_at,
    });

    if detail {
        row["params"] = request.params.0.clone();
        row["hash"] = json!(request.params_sha256);
        row["run"] = match SupportOperation::first_where(SupportOperation::approval_id.eq(request.id)).await? {
            Some(run) => json!({
                "id": run.id,
                "status": run.status,
                "code": run.outcome_code,
                "message": run.outcome_message,
                "finishedAt": run.finished_at,
            }),
            None => Value::Null,
        };
    }

    Ok(row)
}
