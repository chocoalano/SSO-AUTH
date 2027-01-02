//! Support sessions: a person's reading of one tenant's database. Everything here is that
//! person's own; nobody else's session, not even an administrator's, is found.

use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::invalid;
use serde_json::{Value, json};

use crate::http::handlers::superadmin::shell;
use crate::http::handlers::superadmin::support_changes;
use crate::models::{
    AuditEvent, ClosedBy, SupportChangeRequest, SupportMode, SupportSession, SupportStatement, Tenant, TenantStatus,
    User,
};
use crate::tenancy::support::session as lifecycle;

#[laravel::query]
pub struct Listing {
    tenant: Option<String>,
}

/// A person's own sessions, and where to open another.
pub async fn index(
    Authenticated(operator): Authenticated<User>,
    session: Session,
    Query(listing): Query<Listing>,
) -> laravel::Result<Page> {
    let sessions = SupportSession::query()
        .filter(SupportSession::operator_id.eq(operator.id))
        .order_by(SupportSession::id.desc())
        .limit(30)
        .get()
        .await?;
    let tenants = Tenant::query()
        .filter(Tenant::status.eq(TenantStatus::Active) & Tenant::database_name.is_not_null())
        .order_by(Tenant::name.asc())
        .get()
        .await?;
    let rows: Vec<Value> = sessions
        .iter()
        .map(|session| session_row(session, tenants_named(&tenants, session.tenant_id)))
        .collect();
    let rows = fill_missing_tenants(rows, &sessions).await?;

    Ok(inertia::render(
        "superadmin/Support",
        props! {
            admin => shell(&operator, &session),
            tenants => tenants.iter().map(|tenant| json!({ "name": tenant.name, "slug": tenant.slug })).collect::<Vec<_>>(),
            sessions => rows,
            selected => listing.tenant,
            approver => support_changes::is_approver(&operator),
        },
    ))
}

/// One session, with what was asked in it. What came back is fetched statement by statement.
pub async fn show(
    Authenticated(operator): Authenticated<User>,
    session: Session,
    support_session: SupportSession,
) -> laravel::Result<Page> {
    own(&support_session, &operator)?;
    let tenant = Tenant::find_or_fail(support_session.tenant_id).await?;
    let statements = SupportStatement::query()
        .filter(SupportStatement::session_id.eq(support_session.id))
        .order_by(SupportStatement::id.desc())
        .limit(30)
        .get()
        .await?;

    let changes = SupportChangeRequest::query()
        .filter(SupportChangeRequest::session_id.eq(support_session.id))
        .order_by(SupportChangeRequest::id.desc())
        .limit(30)
        .get()
        .await?;
    let mut change_rows = Vec::with_capacity(changes.len());
    for change in &changes {
        change_rows.push(support_changes::row(change).await?);
    }

    Ok(inertia::render(
        "superadmin/Support",
        props! {
            admin => shell(&operator, &session),
            session => session_row(&support_session, Some(&tenant)),
            statements => statements.iter().map(statement_row).collect::<Vec<_>>(),
            changes => change_rows,
            approver => support_changes::is_approver(&operator),
        },
    ))
}

#[laravel::input]
#[validate(authenticated)]
pub struct OpenSession {
    #[validate(
        required.message("Tulis nomor tiket."),
        max_length(120).message("Nomor tiket paling banyak :max karakter.")
    )]
    pub ticket: String,
    #[validate(
        required.message("Tulis alasannya."),
        max_length(1000).message("Alasan paling banyak :max karakter.")
    )]
    pub reason: String,
    #[validate(required.message("Pilih mode sesi."))]
    pub mode: String,
    /// Why the sensitive columns are needed, for a session that reads them. It is kept with the
    /// reason, so the two together have the reason's limit.
    #[validate(max_length(1000).message("Alasan data sensitif paling banyak :max karakter."))]
    pub pii_reason: Option<String>,
}

pub async fn store(
    Authenticated(operator): Authenticated<User>,
    tenant: Tenant,
    Valid(input): Valid<OpenSession>,
) -> laravel::Result<Redirect> {
    let mode = match input.mode.as_str() {
        "ro" => SupportMode::Ro,
        "pii" => SupportMode::Pii,
        _ => invalid!(mode => "Mode sesi tidak dikenal."),
    };
    let mut reason = input.reason.trim().to_owned();
    if mode == SupportMode::Pii {
        let extra = input.pii_reason.as_deref().unwrap_or_default().trim();
        if extra.chars().count() < 20 {
            invalid!(pii_reason => "Tulis alasan membuka data sensitif, paling sedikit 20 karakter.");
        }
        reason = format!("{reason}\n\nAlasan membuka data sensitif: {extra}");
        if reason.chars().count() > lifecycle::LONGEST_REASON {
            invalid!(pii_reason => "Alasan dan alasan data sensitif digabung paling banyak 1.000 karakter. Persingkat salah satunya.");
        }
    }

    let opened = lifecycle::open(&operator, &tenant, &input.ticket, &reason, mode).await?;
    AuditEvent::record_admin(
        &operator,
        Some(&tenant),
        "admin_support_session_opened",
        format!("{} ({})", opened.ticket, mode.name()),
        &opened.reason.chars().take(255).collect::<String>(),
    )
    .await?;

    Ok(Redirect::to(format!("/superadmin/support-sessions/{}", opened.id)))
}

pub async fn destroy(
    Authenticated(operator): Authenticated<User>,
    support_session: SupportSession,
) -> laravel::Result<Redirect> {
    own(&support_session, &operator)?;
    lifecycle::close(&support_session, ClosedBy::Operator).await?;
    let tenant = Tenant::find_or_fail(support_session.tenant_id).await?;
    AuditEvent::record_admin(
        &operator,
        Some(&tenant),
        "admin_support_session_closed",
        support_session.ticket.clone(),
        "Sesi ditutup oleh operator.",
    )
    .await?;

    Ok(Redirect::back().with("status", "Sesi ditutup."))
}

/// Anyone else's session is as good as missing.
pub fn own(session: &SupportSession, operator: &User) -> laravel::Result<()> {
    laravel::abort_unless(session.operator_id == operator.id, 404)
}

fn tenants_named(tenants: &[Tenant], id: u64) -> Option<&Tenant> {
    tenants.iter().find(|tenant| tenant.id == id)
}

/// Sessions of tenants that are no longer open to new ones still show whose they were.
async fn fill_missing_tenants(rows: Vec<Value>, sessions: &[SupportSession]) -> laravel::Result<Vec<Value>> {
    let mut filled = Vec::with_capacity(rows.len());

    for (row, session) in rows.into_iter().zip(sessions) {
        if row["tenant"].is_null() {
            let tenant = Tenant::find(session.tenant_id).await?;
            filled.push(session_row(session, tenant.as_ref()));
        } else {
            filled.push(row);
        }
    }

    Ok(filled)
}

fn session_row(session: &SupportSession, tenant: Option<&Tenant>) -> Value {
    json!({
        "id": session.id,
        "tenant": tenant.map(|tenant| json!({ "name": tenant.name, "slug": tenant.slug })),
        "ticket": session.ticket,
        "reason": session.reason,
        "mode": session.mode,
        "sensitive": session.mode == SupportMode::Pii,
        "openedAt": session.opened_at,
        "expiresAt": session.expires_at,
        "closedAt": session.closed_at,
        "closedBy": session.closed_by,
        "usable": lifecycle::is_usable(session),
    })
}

pub fn statement_row(statement: &SupportStatement) -> Value {
    json!({
        "id": statement.id,
        "sql": statement.sql,
        "status": statement.status,
        "refusal": statement.refusal,
        "rowCount": statement.row_count,
        "truncated": statement.truncated,
        "columns": statement.columns.as_ref().map(|columns| columns.0.clone()),
        "durationMs": statement.duration_ms,
        "error": statement.error,
        "unavailable": statement.error.as_deref().is_some_and(|error| error.contains("permission denied")),
        "createdAt": statement.created_at,
        "finishedAt": statement.finished_at,
    })
}
