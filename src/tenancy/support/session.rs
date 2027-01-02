//! A support session is one person's reading of one tenant's database, for a ticket and a reason.
//! It is opened and closed from wherever the person is, and what the tenant should know of it is
//! written by the `support` queue's worker, which alone holds the support logins' addresses.

use laravel::cache;
use laravel::db::sqlx::AssertSqlSafe;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::invalid;

use super::alerts;
use crate::jobs::RecordSupportEvent;
use crate::models::{
    ClosedBy, SupportEvent, SupportEventKind, SupportMode, SupportSession, SupportStatement, Tenant, TenantStatus, User,
};
use crate::tenancy;

/// How long a session lasts from the moment it opens.
const LIFETIME_MINUTES: i64 = 60;
const LONGEST_TICKET: usize = 120;
pub const LONGEST_REASON: usize = 1_000;

/// Who the database says someone is now, if they may still use support access: the role, the
/// second step and the account are looked at again each time, never taken from a copy in hand.
pub async fn current_operator(id: u64) -> laravel::Result<Option<User>> {
    Ok(User::find(id)
        .await?
        .filter(|user| user.is_support() && user.has_two_factor() && !user.is_suspended()))
}

/// Opens a session, and asks the worker to write it down in the tenant's own database. Nothing
/// can be read in it before that is written.
pub async fn open(
    operator: &User,
    tenant: &Tenant,
    ticket: &str,
    reason: &str,
    mode: SupportMode,
) -> laravel::Result<SupportSession> {
    let operator = current_operator(operator.id).await?.or_abort(403)?;
    let (ticket, reason) = (ticket.trim(), reason.trim());
    if ticket.is_empty() || ticket.chars().count() > LONGEST_TICKET {
        invalid!(ticket => "Tulis nomor tiket, paling banyak 120 karakter.");
    }
    if reason.is_empty() || reason.chars().count() > LONGEST_REASON {
        invalid!(reason => "Tulis alasan, paling banyak 1.000 karakter.");
    }
    let tenant = Tenant::find_or_fail(tenant.id).await?;
    if tenant.status != TenantStatus::Active || tenant.database_name.is_none() {
        invalid!(tenant => "Database tenant ini belum siap untuk akses dukungan.");
    }

    let session = create!(SupportSession {
        tenant_id: tenant.id,
        operator_id: operator.id,
        ticket: ticket,
        reason: reason,
        mode: mode,
        expires_at: laravel::now().plus(LIFETIME_MINUTES.minutes()).timestamp(),
    })
    .await?;
    create!(SupportEvent {
        session_id: session.id,
        kind: SupportEventKind::Opened,
        detail: Some(format!("tiket {ticket}, mode {}", mode.name())),
    })
    .await?;

    if let Err(error) = RecordSupportEvent::opened(&session).dispatch().await {
        // A session nobody wrote down is not left open for use.
        mark_closed(session.id, ClosedBy::Operator).await?;
        return Err(error);
    }
    alerts::session_opened(&session).await;

    Ok(session)
}

/// Whether the session may still be used: not closed, and not at or past its end.
pub fn is_usable(session: &SupportSession) -> bool {
    !session.is_closed() && session.expires_at > laravel::now().timestamp()
}

/// Ends a session, once. What it read is forgotten with it, and the worker writes the end down in
/// the tenant's database.
pub async fn close(session: &SupportSession, by: ClosedBy) -> laravel::Result<()> {
    if mark_closed(session.id, by).await? == 0 {
        return Ok(());
    }
    let kind = if by == ClosedBy::Expiry {
        SupportEventKind::Expired
    } else {
        SupportEventKind::Closed
    };
    create!(SupportEvent {
        session_id: session.id,
        kind: kind,
        detail: Some(format!("ditutup oleh {by:?}").to_lowercase()),
    })
    .await?;
    forget_results(session.id).await?;

    RecordSupportEvent::of(session, kind).dispatch().await?;

    Ok(())
}

/// Closes every session someone has open, as when they are no longer on the support team.
pub async fn close_all_of(operator_id: u64, by: ClosedBy) -> laravel::Result<usize> {
    let open = SupportSession::query()
        .filter(SupportSession::operator_id.eq(operator_id) & SupportSession::closed_at.is_null())
        .get()
        .await?;
    let mut closed = 0;

    for session in &open {
        close(session, by).await?;
        closed += 1;
    }

    Ok(closed)
}

/// Closes the sessions whose time has run out. One that can't be written down in its tenant's
/// database is reported and does not stop the others.
pub async fn expire_due() -> laravel::Result<usize> {
    let due = SupportSession::query()
        .filter(SupportSession::closed_at.is_null() & SupportSession::expires_at.le(laravel::now().timestamp()))
        .get()
        .await?;
    let mut closed = 0;

    for session in &due {
        match close(session, ClosedBy::Expiry).await {
            Ok(()) => closed += 1,
            Err(error) => laravel::report(error),
        }
    }

    Ok(closed)
}

/// Writes what happened to a session in the tenant's own database, as the login of its mode.
pub async fn record(session: &SupportSession, kind: SupportEventKind) -> laravel::Result<()> {
    let detail = match kind {
        SupportEventKind::Opened => {
            let operator = User::find_or_fail(session.operator_id).await?;

            format!(
                "{} <{}>, tiket {}, mode {}, alasan: {}",
                operator.name,
                operator.email,
                session.ticket,
                session.mode.name(),
                session.reason
            )
        }
        _ => format!("tiket {}", session.ticket),
    };
    record_in_tenant(session, kind.name(), &detail).await?;
    cache::put(&recorded(session.id, kind), true, (LIFETIME_MINUTES + 10).minutes()).await
}

/// Whether the tenant's own record of this has been written, as far as the cache remembers.
pub async fn is_recorded(session: &SupportSession, kind: SupportEventKind) -> laravel::Result<bool> {
    Ok(cache::get::<bool>(&recorded(session.id, kind)).await?.unwrap_or(false))
}

/// One entry in `core.support_events`, written in a transaction of its own. The function that
/// writes it is the only way: the roles can't touch the table, and the entry names the login that
/// wrote it, not the name the caller gave.
pub async fn record_in_tenant(session: &SupportSession, kind: &str, detail: &str) -> laravel::Result<()> {
    let tenant = Tenant::find_or_fail(session.tenant_id).await?;
    let role = tenancy::role_name(&tenant, &format!("support_{}", session.mode.name()))?;
    let connection = tenancy::support_connection(&tenant, session.mode)?;

    let outcome = async {
        let mut tx = connection.begin().await?;
        tx.query(AssertSqlSafe(format!(r#"SET LOCAL ROLE "{role}""#)))
            .statement()
            .await?;
        tx.query("SELECT core.record_support_event($1, $2, $3)")
            .bind(session.id.to_string())
            .bind(kind.to_owned())
            .bind(detail.to_owned())
            .statement()
            .await?;

        tx.commit().await
    }
    .await;
    connection.close().await;

    outcome
}

pub fn result_key(statement_id: u64) -> String {
    format!("support:result:{statement_id}")
}

fn recorded(session_id: u64, kind: SupportEventKind) -> String {
    format!("support:recorded:{session_id}:{}", kind.name())
}

async fn mark_closed(session_id: u64, by: ClosedBy) -> laravel::Result<u64> {
    update!(SupportSession::query().filter(SupportSession::id.eq(session_id) & SupportSession::closed_at.is_null()) {
        closed_at: Some(laravel::now().timestamp()),
        closed_by: Some(by),
    })
    .await
}

async fn forget_results(session_id: u64) -> laravel::Result<()> {
    let statements: Vec<u64> = SupportStatement::query()
        .filter(SupportStatement::session_id.eq(session_id))
        .pluck(SupportStatement::id)
        .await?;

    for id in statements {
        cache::forget(&result_key(id)).await?;
    }

    Ok(())
}
