//! The platform's record of proposed changes to a tenant's data. What a change is, who decided
//! about it and how far it has come must stay as the database says; so these go to the table's own
//! triggers and constraints, and to the one function the application moves a change with.

use app::models::{ChangeKind, ChangeStatus, SupportChangeRequest, SupportMode, SupportSession, Tenant, User};
use laravel::db;
use laravel::db::sqlx::AssertSqlSafe;
use laravel::model::create;
use laravel::queue;
use laravel::testing::prelude::*;

use ChangeStatus::{
    Approved, Cancelled, Executed, Executing, Expired, Failed, Previewed, Previewing, Proposed, Rejected,
};

const ALL: [ChangeStatus; 10] = [
    Proposed, Previewing, Previewed, Approved, Rejected, Executing, Executed, Failed, Expired, Cancelled,
];

/// Every move the state machine allows, and no other.
const EDGES: [(ChangeStatus, ChangeStatus); 19] = [
    (Proposed, Previewing),
    (Proposed, Failed),
    (Proposed, Expired),
    (Proposed, Cancelled),
    (Previewing, Previewed),
    (Previewing, Failed),
    (Previewing, Expired),
    (Previewing, Cancelled),
    (Previewed, Approved),
    (Previewed, Rejected),
    (Previewed, Failed),
    (Previewed, Expired),
    (Previewed, Cancelled),
    (Approved, Executing),
    (Approved, Failed),
    (Approved, Expired),
    (Approved, Cancelled),
    (Executing, Executed),
    (Executing, Failed),
];

struct Fixture {
    session: SupportSession,
    proposer: User,
    approver: User,
}

async fn fixture() -> laravel::Result<Fixture> {
    let _jobs = queue::fake();
    let proposer = User::factory().create().await?;
    let approver = User::factory().create().await?;
    let tenant = create!(Tenant {
        name: "PT Maju Jaya",
        slug: "maju-jaya"
    })
    .await?;
    let session = create!(SupportSession {
        tenant_id: tenant.id,
        operator_id: proposer.id,
        ticket: "TKT-100",
        reason: "Memperbaiki nama departemen yang salah ketik",
        mode: SupportMode::Ro,
        expires_at: laravel::now().plus(60.minutes()).timestamp(),
    })
    .await?;

    Ok(Fixture {
        session,
        proposer,
        approver,
    })
}

async fn proposal(fixture: &Fixture) -> laravel::Result<SupportChangeRequest> {
    create!(SupportChangeRequest {
        session_id: fixture.session.id,
        proposer_id: fixture.proposer.id,
        sql: "UPDATE hrms.departments SET name = 'Keuangan' WHERE id = 1",
        kind: ChangeKind::Update,
        table_name: "departments",
        status: Proposed,
        expires_at: laravel::now().plus(4.hours()).timestamp(),
    })
    .await
}

/// A request that has been moved, one legal step at a time, to `target`.
async fn at(fixture: &Fixture, target: ChangeStatus) -> laravel::Result<SupportChangeRequest> {
    let mut request = proposal(fixture).await?;
    let path: &[ChangeStatus] = match target {
        Proposed => &[],
        Previewing => &[Previewing],
        Previewed => &[Previewing, Previewed],
        Approved => &[Previewing, Previewed, Approved],
        Rejected => &[Previewing, Previewed, Rejected],
        Executing => &[Previewing, Previewed, Approved, Executing],
        Executed => &[Previewing, Previewed, Approved, Executing, Executed],
        Failed => &[Failed],
        Expired => &[Expired],
        Cancelled => &[Cancelled],
    };

    for step in path {
        step_to(fixture, &mut request, *step).await?;
    }

    Ok(request)
}

/// Moves a request to `to`, filling in what that move has to carry.
async fn step_to(fixture: &Fixture, request: &mut SupportChangeRequest, to: ChangeStatus) -> laravel::Result<bool> {
    let from = request.status;
    match to {
        Previewed => {
            request.rows_planned = Some(2);
            request.preview_hash = Some("a".repeat(64));
        }
        Approved | Rejected => {
            request.approver_id = Some(fixture.approver.id);
            request.decided_at = Some(laravel::now().timestamp());
            if to == Rejected {
                request.decision_note = Some("Bukan itu yang diminta tiket".to_owned());
            }
        }
        Failed => request.failure = Some("hasil_berbeda".to_owned()),
        Executed => request.executed_at = Some(laravel::now().timestamp()),
        _ => {}
    }

    request.advance(from, to).await
}

/// Whether the database refused the SQL for what the table promises, rather than for a typing
/// mistake in the test. It runs in a savepoint, because a refusal would otherwise end the test's
/// own transaction.
async fn refused(sql: String) -> bool {
    const REASONS: [&str; 9] = [
        "is append-only",
        "keeps what was proposed",
        "only changes by moving",
        "cannot move",
        "starts as a proposal",
        "cannot change after",
        "only made on a previewed",
        "only a failed change",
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
                "refused, but not by the table's own rules: {message}"
            );
            true
        }
    }
}

#[laravel::test]
async fn a_request_cannot_be_deleted_and_its_sql_never_changes(_app: Application) -> laravel::Result<()> {
    let fixture = fixture().await?;
    let request = proposal(&fixture).await?;
    let id = request.id;
    let other = fixture.approver.id;

    for sql in [
        format!("DELETE FROM support_change_requests WHERE id = {id}"),
        "DELETE FROM support_change_requests".to_owned(),
        // Alone it would be refused for the foreign keys that point to it, not for what it holds.
        "TRUNCATE support_change_requests, support_statements, support_events".to_owned(),
        format!("UPDATE support_change_requests SET sql = 'DELETE FROM hrms.employees WHERE id > 0' WHERE id = {id}"),
        format!(
            "UPDATE support_change_requests SET session_id = {} WHERE id = {id}",
            fixture.session.id + 1000
        ),
        format!("UPDATE support_change_requests SET proposer_id = {other} WHERE id = {id}"),
        format!("UPDATE support_change_requests SET table_name = 'employees' WHERE id = {id}"),
        format!("UPDATE support_change_requests SET kind = 'delete' WHERE id = {id}"),
        format!("UPDATE support_change_requests SET expires_at = now() + interval '30 days' WHERE id = {id}"),
        format!("UPDATE support_change_requests SET created_at = now() - interval '1 day' WHERE id = {id}"),
        format!("UPDATE support_change_requests SET id = {} WHERE id = {id}", id + 1000),
    ] {
        assert!(refused(sql.clone()).await, "the database allowed: {sql}");
    }

    let kept = SupportChangeRequest::find_or_fail(id).await?;
    assert_eq!(kept.sql, "UPDATE hrms.departments SET name = 'Keuangan' WHERE id = 1");
    assert_eq!(kept.status, Proposed);

    // Even a request that is over cannot be changed at all.
    let mut over = at(&fixture, Executed).await?;
    assert!(!step_to(&fixture, &mut over, Failed).await.unwrap_or(false));
    assert!(
        refused(format!(
            "UPDATE support_change_requests SET status = 'failed', failure = 'x' WHERE id = {}",
            over.id
        ))
        .await,
        "a change that was carried out was marked as failed"
    );

    Ok(())
}

#[laravel::test]
async fn advance_moves_only_along_allowed_edges(_app: Application) -> laravel::Result<()> {
    let fixture = fixture().await?;

    // Each allowed move works, once, and says it did.
    for (from, to) in EDGES {
        let mut request = at(&fixture, from).await?;
        assert!(
            step_to(&fixture, &mut request, to).await?,
            "{from:?} -> {to:?} should be allowed"
        );
        assert_eq!(request.status, to);
        assert_eq!(SupportChangeRequest::find_or_fail(request.id).await?.status, to);
    }

    // Every other move is refused by the application and, apart from it, by the database.
    for from in ALL {
        let request = at(&fixture, from).await?;
        for to in ALL {
            if EDGES.contains(&(from, to)) {
                continue;
            }
            let mut attempt = request.clone();
            let outcome = attempt.advance(from, to).await;
            assert!(
                outcome.is_err(),
                "{from:?} -> {to:?} was not refused by the application"
            );
            assert_eq!(SupportChangeRequest::find_or_fail(request.id).await?.status, from);
            assert!(
                refused(format!(
                    "UPDATE support_change_requests SET status = '{}' WHERE id = {}",
                    status_name(to),
                    request.id
                ))
                .await,
                "{from:?} -> {to:?} was not refused by the database"
            );
        }
    }

    // A request that is no longer where the caller thought it was is a plain `false`.
    let mut moved = at(&fixture, Previewed).await?;
    let mut stale = moved.clone();
    assert!(step_to(&fixture, &mut moved, Approved).await?);
    assert!(!step_to(&fixture, &mut stale, Rejected).await?);
    assert_eq!(SupportChangeRequest::find_or_fail(moved.id).await?.status, Approved);

    Ok(())
}

fn status_name(status: ChangeStatus) -> &'static str {
    match status {
        Proposed => "proposed",
        Previewing => "previewing",
        Previewed => "previewed",
        Approved => "approved",
        Rejected => "rejected",
        Executing => "executing",
        Executed => "executed",
        Failed => "failed",
        Expired => "expired",
        Cancelled => "cancelled",
    }
}

#[laravel::test]
async fn two_concurrent_advances_from_previewed_to_approved_only_one_wins(_app: Application) -> laravel::Result<()> {
    let fixture = fixture().await?;
    let request = at(&fixture, Previewed).await?;
    let second = User::factory().create().await?;
    let (mut first_try, mut second_try) = (request.clone(), request.clone());
    first_try.approver_id = Some(fixture.approver.id);
    first_try.decided_at = Some(laravel::now().timestamp());
    second_try.approver_id = Some(second.id);
    second_try.decided_at = Some(laravel::now().timestamp());

    let (a, b) = tokio::join!(
        first_try.advance(Previewed, Approved),
        second_try.advance(Previewed, Approved)
    );
    let (a, b) = (a?, b?);

    assert!(a ^ b, "exactly one approval wins, got {a} and {b}");
    let stored = SupportChangeRequest::find_or_fail(request.id).await?;
    assert_eq!(stored.status, Approved);
    let winner = if a { fixture.approver.id } else { second.id };
    assert_eq!(stored.approver_id, Some(winner));

    Ok(())
}

#[laravel::test]
async fn an_approver_cannot_be_the_proposer_by_a_database_check(_app: Application) -> laravel::Result<()> {
    let fixture = fixture().await?;
    let request = at(&fixture, Previewed).await?;
    let proposer = fixture.proposer.id;

    assert!(
        refused(format!(
            "UPDATE support_change_requests SET status = 'approved', approver_id = {proposer}, decided_at = now() WHERE id = {}",
            request.id
        ))
        .await,
        "the proposer approved their own change"
    );

    let mut own = request.clone();
    own.approver_id = Some(proposer);
    own.decided_at = Some(laravel::now().timestamp());
    assert!(own.advance(Previewed, Approved).await.is_err());
    assert_eq!(SupportChangeRequest::find_or_fail(request.id).await?.status, Previewed);

    Ok(())
}

#[laravel::test]
async fn a_request_starts_as_a_proposal_and_carries_what_each_state_needs(_app: Application) -> laravel::Result<()> {
    let fixture = fixture().await?;
    let (session, proposer) = (fixture.session.id, fixture.proposer.id);
    let insert = |extra_columns: &str, extra_values: &str| {
        format!(
            "INSERT INTO support_change_requests (session_id, proposer_id, sql, kind, table_name, status, expires_at{extra_columns})
             VALUES ({session}, {proposer}, 'UPDATE hrms.departments SET name = ''X'' WHERE id = 1', 'update', 'departments', {extra_values})"
        )
    };
    let soon = "now() + interval '4 hours'";

    // A request is born a proposal with nothing decided.
    for sql in [
        insert("", &format!("'approved', {soon}")),
        insert(", preview_hash", &format!("'proposed', {soon}, repeat('a', 64)")),
        insert(", approver_id", &format!("'proposed', {soon}, {}", fixture.approver.id)),
    ] {
        assert!(refused(sql.clone()).await, "the database allowed: {sql}");
    }
    for (kind, table) in [("merge", "departments"), ("update", ""), ("update", "Departments")] {
        let sql = format!(
            "INSERT INTO support_change_requests (session_id, proposer_id, sql, kind, table_name, status, expires_at)
             VALUES ({session}, {proposer}, 'UPDATE x SET a = 1 WHERE id = 1', '{kind}', '{table}', 'proposed', {soon})"
        );
        assert!(refused(sql.clone()).await, "the database allowed: {sql}");
    }
    let empty_sql = format!(
        "INSERT INTO support_change_requests (session_id, proposer_id, sql, kind, table_name, status, expires_at)
         VALUES ({session}, {proposer}, '   ', 'update', 'departments', 'proposed', {soon})"
    );
    assert!(refused(empty_sql).await, "a change with no statement");
    let expired_already = format!(
        "INSERT INTO support_change_requests (session_id, proposer_id, sql, kind, table_name, status, expires_at)
         VALUES ({session}, {proposer}, 'UPDATE x SET a = 1 WHERE id = 1', 'update', 'departments', 'proposed', now() - interval '1 minute')"
    );
    assert!(refused(expired_already).await, "a change that expired before it began");

    // What each state needs, and what only some states may hold.
    let previewing = at(&fixture, Previewing).await?;
    let id = previewing.id;
    for sql in [
        format!("UPDATE support_change_requests SET status = 'previewed' WHERE id = {id}"),
        format!(
            "UPDATE support_change_requests SET status = 'previewed', rows_planned = -1, preview_hash = repeat('a', 64) WHERE id = {id}"
        ),
        format!(
            "UPDATE support_change_requests SET status = 'previewed', rows_planned = 1, preview_hash = 'bukan-hash' WHERE id = {id}"
        ),
        format!("UPDATE support_change_requests SET status = 'failed' WHERE id = {id}"),
        format!("UPDATE support_change_requests SET status = 'failed', failure = '' WHERE id = {id}"),
        format!(
            "UPDATE support_change_requests SET status = 'previewed', rows_planned = 1, preview_hash = repeat('a', 64), failure = 'x' WHERE id = {id}"
        ),
        format!(
            "UPDATE support_change_requests SET status = 'previewed', rows_planned = 1, preview_hash = repeat('a', 64), approver_id = {} WHERE id = {id}",
            fixture.approver.id
        ),
    ] {
        assert!(refused(sql.clone()).await, "the database allowed: {sql}");
    }

    let previewed = at(&fixture, Previewed).await?;
    let id = previewed.id;
    for sql in [
        // A decision needs someone to have made it, and when.
        format!("UPDATE support_change_requests SET status = 'approved' WHERE id = {id}"),
        format!(
            "UPDATE support_change_requests SET status = 'approved', approver_id = {} WHERE id = {id}",
            fixture.approver.id
        ),
        // A rejection needs its reason.
        format!(
            "UPDATE support_change_requests SET status = 'rejected', approver_id = {}, decided_at = now() WHERE id = {id}",
            fixture.approver.id
        ),
        format!(
            "UPDATE support_change_requests SET status = 'rejected', approver_id = {}, decided_at = now(), decision_note = '  ' WHERE id = {id}",
            fixture.approver.id
        ),
        // What the approver saw cannot be swapped when the decision is made.
        format!(
            "UPDATE support_change_requests SET status = 'approved', approver_id = {}, decided_at = now(), preview_hash = repeat('b', 64) WHERE id = {id}",
            fixture.approver.id
        ),
        format!(
            "UPDATE support_change_requests SET status = 'approved', approver_id = {}, decided_at = now(), rows_planned = 1 WHERE id = {id}",
            fixture.approver.id
        ),
        format!(
            "UPDATE support_change_requests SET status = 'approved', approver_id = {}, decided_at = now(), needs_admin = true WHERE id = {id}",
            fixture.approver.id
        ),
    ] {
        assert!(refused(sql.clone()).await, "the database allowed: {sql}");
    }

    // It is no longer possible to say a change was carried out when nothing ran it.
    let approved = at(&fixture, Approved).await?;
    for sql in [
        format!(
            "UPDATE support_change_requests SET status = 'executed', executed_at = now() WHERE id = {}",
            approved.id
        ),
        format!(
            "UPDATE support_change_requests SET status = 'executing', executed_at = now() WHERE id = {}",
            approved.id
        ),
    ] {
        assert!(refused(sql.clone()).await, "the database allowed: {sql}");
    }
    let executing = at(&fixture, Executing).await?;
    assert!(
        refused(format!(
            "UPDATE support_change_requests SET status = 'executed' WHERE id = {}",
            executing.id
        ))
        .await,
        "a change that ran, with no time it ran"
    );

    Ok(())
}

#[laravel::test]
async fn events_and_statements_can_name_the_change_they_belong_to(_app: Application) -> laravel::Result<()> {
    let fixture = fixture().await?;
    let request = proposal(&fixture).await?;
    let id = request.id;
    let session = fixture.session.id;

    for kind in [
        "change_proposed",
        "change_previewed",
        "change_approved",
        "change_rejected",
        "change_cancelled",
        "change_committed",
        "change_failed",
    ] {
        db::query!("INSERT INTO support_events (session_id, kind, change_request_id) VALUES ({session}, {kind}, {id})")
            .insert()
            .await?;
    }
    assert!(
        refused(format!(
            "INSERT INTO support_events (session_id, kind) VALUES ({session}, 'change_hapus')"
        ))
        .await,
        "an event of a kind nothing writes"
    );
    db::query!(
        "INSERT INTO support_statements (session_id, sql, status, change_request_id, finished_at)
         VALUES ({session}, 'UPDATE hrms.departments SET name = 1 WHERE id = 1', 'done', {id}, now())"
    )
    .insert()
    .await?;

    Ok(())
}
