//! Changes to a tenant's data that support staff propose, and where the second person finds them.
//! A change is seen by whoever proposed it and by the people who may decide about it, and nobody
//! else; to the rest it is as good as missing.

use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::http::handlers::superadmin::shell;
use crate::http::handlers::superadmin::support_sessions::own;
use crate::models::{AuditEvent, ChangeStatus, SupportChangeRequest, SupportRole, SupportSession, Tenant, User};
use crate::tenancy::support::changes;

/// What waits for a decision from someone other than who proposed it. Only approvers see it.
pub async fn index(Authenticated(approver): Authenticated<User>, session: Session) -> laravel::Result<Page> {
    laravel::abort_unless(is_approver(&approver), 403)?;
    let waiting = SupportChangeRequest::query()
        .filter(
            SupportChangeRequest::status.eq(ChangeStatus::Previewed)
                & SupportChangeRequest::proposer_id.ne(approver.id)
                & SupportChangeRequest::expires_at.gt(laravel::now().timestamp()),
        )
        .order_by(SupportChangeRequest::id.asc())
        .limit(100)
        .get()
        .await?;
    let mut rows = Vec::with_capacity(waiting.len());
    for request in &waiting {
        rows.push(row(request).await?);
    }

    Ok(inertia::render(
        "superadmin/SupportChanges",
        props! {
            admin => shell(&approver, &session),
            queue => rows,
        },
    ))
}

/// One change, with what it would do. The preview comes from where it is kept for a few hours.
pub async fn show(
    Authenticated(user): Authenticated<User>,
    session: Session,
    support_change_request: SupportChangeRequest,
) -> laravel::Result<Page> {
    laravel::abort_unless(may_see(&user, &support_change_request), 404)?;
    let preview = changes::preview(support_change_request.id, &user).await?;

    Ok(inertia::render(
        "superadmin/SupportChanges",
        props! {
            admin => shell(&user, &session),
            change => row(&support_change_request).await?,
            preview => preview,
            can_decide => is_approver(&user) && support_change_request.proposer_id != user.id,
            can_cancel => support_change_request.proposer_id == user.id && !support_change_request.status.is_over(),
        },
    ))
}

#[laravel::input]
#[validate(authenticated)]
pub struct Propose {
    #[validate(
        required.message("Tulis pernyataan perubahan."),
        max_length(8000).message("Pernyataan terlalu panjang. Batasnya 8.000 karakter.")
    )]
    pub sql: String,
}

/// A proposal on the person's own session; it is rehearsed at once, and the page that follows
/// shows what came of it.
pub async fn store(
    Authenticated(operator): Authenticated<User>,
    support_session: SupportSession,
    Valid(input): Valid<Propose>,
) -> laravel::Result<Redirect> {
    own(&support_session, &operator)?;
    let request = changes::propose(&support_session, &operator, &input.sql).await?;
    let tenant = Tenant::find_or_fail(support_session.tenant_id).await?;
    AuditEvent::record_admin(
        &operator,
        Some(&tenant),
        "admin_support_change_proposed",
        format!("{} ({})", support_session.ticket, request.table_name),
        &format!("Usul perubahan {} pada {}", request.kind.name(), request.table_name),
    )
    .await?;

    Ok(Redirect::to(format!("/superadmin/support-changes/{}", request.id)))
}

/// The proposer takes the change back.
pub async fn destroy(
    Authenticated(operator): Authenticated<User>,
    support_change_request: SupportChangeRequest,
) -> laravel::Result<Redirect> {
    laravel::abort_unless(support_change_request.proposer_id == operator.id, 404)?;
    changes::cancel(support_change_request.id, &operator).await?;

    Ok(Redirect::back().with("status", "Usul dibatalkan."))
}

pub fn is_approver(user: &User) -> bool {
    user.support_role
        .is_some_and(|role| role.at_least(SupportRole::Approver))
}

fn may_see(user: &User, request: &SupportChangeRequest) -> bool {
    request.proposer_id == user.id || is_approver(user)
}

/// A change as the pages list it: what it is and how far it has come, never what it holds.
pub async fn row(request: &SupportChangeRequest) -> laravel::Result<Value> {
    let session = SupportSession::find_or_fail(request.session_id).await?;
    let tenant = Tenant::find(session.tenant_id).await?;
    let proposer = User::find(request.proposer_id).await?;
    let approver = match request.approver_id {
        Some(id) => User::find(id).await?,
        None => None,
    };

    Ok(json!({
        "id": request.id,
        "sessionId": request.session_id,
        "tenant": tenant.map(|tenant| json!({ "name": tenant.name, "slug": tenant.slug })),
        "ticket": session.ticket,
        "reason": session.reason,
        "proposer": proposer.map(|user| user.name),
        "approver": approver.map(|user| user.name),
        "sql": request.sql,
        "kind": request.kind,
        "table": request.table_name,
        "rows": request.rows_planned,
        "hash": request.preview_hash,
        "needsAdmin": request.needs_admin,
        "status": request.status,
        "failure": request.failure.as_deref().map(changes::explain),
        "decisionNote": request.decision_note,
        "expiresAt": request.expires_at,
        "decidedAt": request.decided_at,
        "executedAt": request.executed_at,
        "createdAt": request.created_at,
    }))
}
