//! The platform's record of support access: what was asked, by whom, and what came of it. Only
//! the database can promise nobody rewrites it, so these go to the triggers and constraints.

use app::models::{
    ClosedBy, StatementStatus, SupportEvent, SupportEventKind, SupportMode, SupportRole, SupportSession,
    SupportStatement, Tenant, User,
};
use laravel::db;
use laravel::db::sqlx::AssertSqlSafe;
use laravel::model::create;
use laravel::queue;
use laravel::testing::prelude::*;

async fn session() -> laravel::Result<SupportSession> {
    let _jobs = queue::fake();
    let operator = User::factory().create().await?;
    let tenant = create!(Tenant {
        name: "PT Maju Jaya",
        slug: "maju-jaya"
    })
    .await?;

    create!(SupportSession {
        tenant_id: tenant.id,
        operator_id: operator.id,
        ticket: "TKT-100",
        reason: "Memeriksa laporan gaji yang selisih",
        mode: SupportMode::Ro,
        expires_at: laravel::now().plus(60.minutes()).timestamp(),
    })
    .await
}

async fn statement(session: &SupportSession) -> laravel::Result<SupportStatement> {
    create!(SupportStatement {
        session_id: session.id,
        sql: "SELECT id FROM hrms.employees",
        status: StatementStatus::Queued,
    })
    .await
}

/// Whether the database refused the SQL for what the tables promise, rather than for a typing
/// mistake in the test. It runs in a savepoint, because a refusal would otherwise end the test's
/// own transaction.
async fn refused(sql: String) -> bool {
    const REASONS: [&str; 7] = [
        "is append-only",
        "cannot change",
        "can only change by closing",
        "changes nothing else",
        "keeps what was asked",
        "cannot be queued again",
        "violates check constraint",
    ];
    let outcome = db::transaction(async |tx| {
        tx.query(AssertSqlSafe(sql)).unprepared().await?;

        Ok(())
    })
    .await;

    match outcome {
        Ok(()) => false,
        Err(error) => {
            let message = error.to_string();
            assert!(
                REASONS.iter().any(|reason| message.contains(reason)),
                "refused, but not by the tables' own rules: {message}"
            );
            true
        }
    }
}

async fn events() -> laravel::Result<i64> {
    let count: Option<i64> = db::query!("SELECT count(*) FROM support_events").scalar().await?;

    Ok(count.unwrap_or_default())
}

#[laravel::test]
async fn support_statements_and_events_cannot_be_updated_or_deleted(_app: Application) -> laravel::Result<()> {
    let session = session().await?;
    let statement = statement(&session).await?;
    let event = create!(SupportEvent {
        session_id: session.id,
        kind: SupportEventKind::Opened,
    })
    .await?;

    for sql in [
        format!("UPDATE support_events SET detail = 'diubah' WHERE id = {}", event.id),
        format!("UPDATE support_events SET kind = 'closed' WHERE id = {}", event.id),
        format!("DELETE FROM support_events WHERE id = {}", event.id),
        "DELETE FROM support_events".to_owned(),
        "TRUNCATE support_events".to_owned(),
        // What was asked never changes, even before it has run.
        format!(
            "UPDATE support_statements SET sql = 'SELECT 1' WHERE id = {}",
            statement.id
        ),
        format!(
            "UPDATE support_statements SET session_id = {} WHERE id = {}",
            session.id + 1000,
            statement.id
        ),
        format!("DELETE FROM support_statements WHERE id = {}", statement.id),
        "DELETE FROM support_statements".to_owned(),
        "TRUNCATE support_statements".to_owned(),
    ] {
        assert!(refused(sql.clone()).await, "the database allowed: {sql}");
    }

    assert_eq!(events().await?, 1);
    let kept = SupportStatement::find_or_fail(statement.id).await?;
    assert_eq!(kept.sql, "SELECT id FROM hrms.employees");
    assert_eq!(kept.status, StatementStatus::Queued);

    Ok(())
}

#[laravel::test]
async fn a_statement_is_finished_once_and_stays_as_finished(_app: Application) -> laravel::Result<()> {
    let session = session().await?;
    let statement = statement(&session).await?;
    let id = statement.id;

    db::query!("UPDATE support_statements SET status = 'running' WHERE id = {id}")
        .statement()
        .await?;
    assert!(
        refused(format!(
            "UPDATE support_statements SET status = 'queued' WHERE id = {id}"
        ))
        .await,
        "a statement that started went back to the queue"
    );
    db::query!(
        "UPDATE support_statements SET status = 'done', row_count = 3, truncated = false, duration_ms = 12,
         columns = '[\"id\"]'::json, finished_at = now() WHERE id = {id}"
    )
    .statement()
    .await?;

    for sql in [
        format!("UPDATE support_statements SET row_count = 4 WHERE id = {id}"),
        format!("UPDATE support_statements SET status = 'error', error = 'x' WHERE id = {id}"),
        format!("UPDATE support_statements SET finished_at = now() WHERE id = {id}"),
        format!("DELETE FROM support_statements WHERE id = {id}"),
    ] {
        assert!(refused(sql.clone()).await, "a finished statement was changed by: {sql}");
    }

    let kept = SupportStatement::find_or_fail(id).await?;
    assert_eq!(kept.status, StatementStatus::Done);
    assert_eq!(kept.row_count, Some(3));

    Ok(())
}

#[laravel::test]
async fn a_statement_cannot_be_finished_without_saying_how(_app: Application) -> laravel::Result<()> {
    let session = session().await?;
    let id = statement(&session).await?.id;

    for sql in [
        // A result without a finish time, and a finish time without a result.
        format!("UPDATE support_statements SET status = 'done' WHERE id = {id}"),
        format!("UPDATE support_statements SET finished_at = now() WHERE id = {id}"),
        format!("UPDATE support_statements SET status = 'terbang' WHERE id = {id}"),
    ] {
        assert!(refused(sql.clone()).await, "the database allowed: {sql}");
    }

    Ok(())
}

#[laravel::test]
async fn a_session_can_only_be_closed_once_and_never_deleted(_app: Application) -> laravel::Result<()> {
    let session = session().await?;
    let id = session.id;

    for sql in [
        format!("UPDATE support_sessions SET reason = 'alasan lain' WHERE id = {id}"),
        format!("UPDATE support_sessions SET ticket = 'TKT-999' WHERE id = {id}"),
        format!("UPDATE support_sessions SET tenant_id = tenant_id + 1 WHERE id = {id}"),
        format!("UPDATE support_sessions SET operator_id = operator_id + 1 WHERE id = {id}"),
        format!("UPDATE support_sessions SET mode = 'pii' WHERE id = {id}"),
        format!("UPDATE support_sessions SET expires_at = expires_at + interval '1 day' WHERE id = {id}"),
        // Closing needs both who and when.
        format!("UPDATE support_sessions SET closed_at = now() WHERE id = {id}"),
        format!("UPDATE support_sessions SET closed_by = 'operator' WHERE id = {id}"),
        format!("DELETE FROM support_sessions WHERE id = {id}"),
        // Alone, a table other tables point at can't be emptied anyway; all three together can.
        "TRUNCATE support_sessions, support_change_requests, support_statements, support_events".to_owned(),
    ] {
        assert!(refused(sql.clone()).await, "the database allowed: {sql}");
    }

    db::query!("UPDATE support_sessions SET closed_at = now(), closed_by = 'operator' WHERE id = {id}")
        .statement()
        .await?;
    let closed = SupportSession::find_or_fail(id).await?;
    assert_eq!(closed.closed_by, Some(ClosedBy::Operator));
    assert!(closed.closed_at.is_some());

    for sql in [
        format!("UPDATE support_sessions SET closed_by = 'expiry' WHERE id = {id}"),
        format!("UPDATE support_sessions SET closed_at = now() WHERE id = {id}"),
        format!("UPDATE support_sessions SET closed_at = NULL, closed_by = NULL WHERE id = {id}"),
        format!("DELETE FROM support_sessions WHERE id = {id}"),
    ] {
        assert!(refused(sql.clone()).await, "a closed session was changed by: {sql}");
    }

    let still = SupportSession::find_or_fail(id).await?;
    assert_eq!(still.closed_by, Some(ClosedBy::Operator));

    Ok(())
}

#[laravel::test]
async fn a_session_needs_a_ticket_a_reason_and_a_known_mode(_app: Application) -> laravel::Result<()> {
    let session = session().await?;
    let (tenant, operator) = (session.tenant_id, session.operator_id);

    for (ticket, reason, mode) in [
        ("", "alasan", "ro"),
        ("   ", "alasan", "ro"),
        ("TKT-1", "", "ro"),
        ("TKT-1", "  ", "ro"),
        ("TKT-1", "alasan", "rw"),
        ("TKT-1", "alasan", ""),
    ] {
        let sql = format!(
            "INSERT INTO support_sessions (tenant_id, operator_id, ticket, reason, mode, expires_at)
             VALUES ({tenant}, {operator}, '{ticket}', '{reason}', '{mode}', now() + interval '1 hour')"
        );
        assert!(refused(sql.clone()).await, "the database allowed: {sql}");
    }
    let backwards = format!(
        "INSERT INTO support_sessions (tenant_id, operator_id, ticket, reason, mode, expires_at)
         VALUES ({tenant}, {operator}, 'TKT-1', 'alasan', 'ro', now() - interval '1 minute')"
    );
    assert!(refused(backwards).await, "a session that ended before it began");

    Ok(())
}

#[laravel::test]
async fn an_event_has_a_known_kind(_app: Application) -> laravel::Result<()> {
    let session = session().await?;
    let id = session.id;

    assert!(
        refused(format!(
            "INSERT INTO support_events (session_id, kind) VALUES ({id}, 'dihapus')"
        ))
        .await,
        "an event of a kind nothing writes"
    );
    for kind in ["opened", "closed", "expired", "unmasked"] {
        db::query!("INSERT INTO support_events (session_id, kind) VALUES ({id}, {kind})")
            .insert()
            .await?;
    }

    Ok(())
}

#[laravel::test]
async fn a_user_has_no_support_role_by_default(_app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    assert_eq!(user.support_role, None);
    assert!(!user.is_support());
    // Neither a superadmin nor a confirmed second step gives one.
    let admin = User::factory()
        .with_two_factor("GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ")
        .superadmin()
        .create()
        .await?;
    assert_eq!(admin.support_role, None);
    assert!(!admin.is_support());

    let operator = User::factory().support(SupportRole::Operator).create().await?;
    let stored = User::find_or_fail(operator.id).await?;
    assert_eq!(stored.support_role, Some(SupportRole::Operator));
    assert!(stored.is_support());

    Ok(())
}

#[laravel::test]
async fn support_roles_rank_operator_below_approver_below_admin(_app: Application) {
    assert!(SupportRole::Operator < SupportRole::Approver);
    assert!(SupportRole::Approver < SupportRole::Admin);
    assert!(SupportRole::Admin.at_least(SupportRole::Operator));
    assert!(SupportRole::Approver.at_least(SupportRole::Approver));
    assert!(!SupportRole::Operator.at_least(SupportRole::Approver));
}

#[laravel::test]
async fn a_role_nobody_defined_cannot_be_stored_on_a_user(_app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let id = user.id;

    assert!(
        refused(format!("UPDATE users SET support_role = 'dewa' WHERE id = {id}")).await,
        "a role the application does not know"
    );

    Ok(())
}
