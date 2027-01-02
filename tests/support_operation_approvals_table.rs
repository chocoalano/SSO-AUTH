//! The platform's record of requests for a second person's agreement to a named operation. What was
//! asked (the tenant, the operation, the exact parameters and their hash) must stay as it was when
//! the second person decided; so these go to the table's own triggers and constraints, and to the one
//! function the application moves a request with.

use app::models::{ApprovalStatus, OperationRisk, SupportOperationApproval, Tenant, User};
use app::tenancy::support::operation_catalog::params_sha256;
use laravel::db;
use laravel::db::Json;
use laravel::db::sqlx::AssertSqlSafe;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::json;

use ApprovalStatus::{Approved, Cancelled, Expired, Pending, Rejected, Used};

const ALL: [ApprovalStatus; 6] = [Pending, Approved, Rejected, Cancelled, Expired, Used];

/// Every move the state machine allows, and no other.
const EDGES: [(ApprovalStatus, ApprovalStatus); 7] = [
    (Pending, Approved),
    (Pending, Rejected),
    (Pending, Cancelled),
    (Pending, Expired),
    (Approved, Used),
    (Approved, Cancelled),
    (Approved, Expired),
];

const REASON: &str = "Karyawan dipindahkan ke divisi SDM dan butuh peran baru";

struct Fixture {
    tenant: Tenant,
    requester: User,
    approver: User,
}

async fn fixture() -> laravel::Result<Fixture> {
    Ok(Fixture {
        requester: User::factory().create().await?,
        approver: User::factory().create().await?,
        tenant: create!(Tenant {
            name: "PT Maju Jaya",
            slug: "maju-jaya"
        })
        .await?,
    })
}

fn params() -> serde_json::Value {
    json!({ "employee_number": "E-001", "role": "hr_manager" })
}

async fn request(fixture: &Fixture) -> laravel::Result<SupportOperationApproval> {
    create!(SupportOperationApproval {
        tenant_id: fixture.tenant.id,
        requester_id: fixture.requester.id,
        operation: "employees.role.add",
        params: Json(params()),
        params_sha256: params_sha256(&params()),
        ticket: "TKT-700",
        reason: REASON,
        risk: OperationRisk::High,
        status: Pending,
        expires_at: laravel::now().plus(4.hours()).timestamp(),
    })
    .await
}

/// A request that has been moved, one legal step at a time, to `target`.
async fn at(fixture: &Fixture, target: ApprovalStatus) -> laravel::Result<SupportOperationApproval> {
    let mut request = request(fixture).await?;
    let path: &[ApprovalStatus] = match target {
        Pending => &[],
        Approved => &[Approved],
        Rejected => &[Rejected],
        Cancelled => &[Cancelled],
        Expired => &[Expired],
        Used => &[Approved, Used],
    };

    for step in path {
        step_to(fixture, &mut request, *step).await?;
    }

    Ok(request)
}

/// Moves a request to `to`, filling in what that move has to carry.
async fn step_to(
    fixture: &Fixture,
    request: &mut SupportOperationApproval,
    to: ApprovalStatus,
) -> laravel::Result<bool> {
    let from = request.status;
    match to {
        Approved | Rejected => {
            request.approver_id = Some(fixture.approver.id);
            request.decided_at = Some(laravel::now().timestamp());
            if to == Rejected {
                request.decision_note = Some("Bukan peran yang diminta tiket".to_owned());
            }
        }
        Used => request.used_at = Some(laravel::now().timestamp()),
        _ => {}
    }

    request.advance(from, to).await
}

fn status_name(status: ApprovalStatus) -> &'static str {
    match status {
        Pending => "pending",
        Approved => "approved",
        Rejected => "rejected",
        Cancelled => "cancelled",
        Expired => "expired",
        Used => "used",
    }
}

/// Whether the database refused the SQL for what the table promises, rather than for a typing
/// mistake in the test. It runs in a transaction of its own, which a refusal ends.
async fn refused(sql: String) -> bool {
    const REASONS: [&str; 9] = [
        "is append-only",
        "keeps what was asked",
        "only changes by moving",
        "cannot move",
        "starts as a pending request",
        "only made on a pending",
        "only an approved",
        "violates check constraint",
        "cannot be decided",
    ];

    refused_for(sql, &REASONS).await
}

/// The same, for one reason in particular.
async fn refused_because(sql: String, reason: &str) -> bool {
    refused_for(sql, &[reason]).await
}

async fn refused_for(sql: String, reasons: &[&str]) -> bool {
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
                reasons.iter().any(|reason| message.contains(reason)),
                "refused, but not by the table's own rules: {message}"
            );
            true
        }
    }
}

#[laravel::test]
async fn an_approval_row_cannot_be_deleted_or_truncated(_app: Application) -> laravel::Result<()> {
    let fixture = fixture().await?;
    let request = request(&fixture).await?;

    for sql in [
        format!("DELETE FROM support_operation_approvals WHERE id = {}", request.id),
        "DELETE FROM support_operation_approvals".to_owned(),
    ] {
        assert!(refused(sql.clone()).await, "the database allowed: {sql}");
    }
    // Since `support_operations` names these rows by a foreign key, a plain TRUNCATE is refused by
    // PostgreSQL before the trigger is asked, and CASCADE goes through that key: only the trigger of
    // this very table stands in its way, and it must be the one that answers.
    assert!(
        refused_because(
            "TRUNCATE support_operation_approvals".to_owned(),
            "cannot truncate a table referenced in a foreign key constraint"
        )
        .await,
        "a plain TRUNCATE was allowed"
    );
    assert!(
        refused_because(
            "TRUNCATE support_operation_approvals CASCADE".to_owned(),
            "support_operation_approvals is append-only"
        )
        .await,
        "TRUNCATE ... CASCADE got past the table's own trigger"
    );
    assert_eq!(
        SupportOperationApproval::find_or_fail(request.id).await?.status,
        Pending
    );

    // Not even one that is over.
    let used = at(&fixture, Used).await?;
    assert!(
        refused(format!(
            "DELETE FROM support_operation_approvals WHERE id = {}",
            used.id
        ))
        .await,
        "a used approval was deleted"
    );

    Ok(())
}

#[laravel::test]
async fn what_was_asked_never_changes(_app: Application) -> laravel::Result<()> {
    let fixture = fixture().await?;
    let request = request(&fixture).await?;
    let id = request.id;
    let other = fixture.approver.id;
    let other_hash = params_sha256(&json!({ "employee_number": "E-002", "role": "hr_manager" }));

    for sql in [
        format!(
            "UPDATE support_operation_approvals SET tenant_id = {} WHERE id = {id}",
            request.tenant_id + 1000
        ),
        format!("UPDATE support_operation_approvals SET requester_id = {other} WHERE id = {id}"),
        format!("UPDATE support_operation_approvals SET operation = 'employees.permission.grant' WHERE id = {id}"),
        format!(
            "UPDATE support_operation_approvals SET params = '{{\"employee_number\":\"E-002\",\"role\":\"hr_manager\"}}'::json WHERE id = {id}"
        ),
        format!("UPDATE support_operation_approvals SET params_sha256 = '{other_hash}' WHERE id = {id}"),
        format!("UPDATE support_operation_approvals SET ticket = 'TKT-999' WHERE id = {id}"),
        format!(
            "UPDATE support_operation_approvals SET reason = 'Alasan lain yang cukup panjang untuk dicatat' WHERE id = {id}"
        ),
        format!("UPDATE support_operation_approvals SET risk = 'low' WHERE id = {id}"),
        format!("UPDATE support_operation_approvals SET expires_at = now() + interval '20 hours' WHERE id = {id}"),
        format!("UPDATE support_operation_approvals SET created_at = now() - interval '1 day' WHERE id = {id}"),
        format!(
            "UPDATE support_operation_approvals SET id = {} WHERE id = {id}",
            id + 1000
        ),
    ] {
        assert!(refused(sql.clone()).await, "the database allowed: {sql}");
    }
    let kept = SupportOperationApproval::find_or_fail(id).await?;
    assert_eq!(kept.params.0, params());
    assert_eq!(kept.params_sha256, params_sha256(&params()));
    assert_eq!(kept.operation, "employees.role.add");
    assert_eq!(kept.requester_id, fixture.requester.id);

    // The identity stays frozen after a decision as well, and after the request is over.
    let mut decided = at(&fixture, Approved).await?;
    assert!(
        refused(format!(
            "UPDATE support_operation_approvals SET params_sha256 = '{other_hash}' WHERE id = {}",
            decided.id
        ))
        .await
    );
    assert!(step_to(&fixture, &mut decided, Used).await?);
    assert!(
        refused(format!(
            "UPDATE support_operation_approvals SET tenant_id = {} WHERE id = {}",
            request.tenant_id + 1,
            decided.id
        ))
        .await
    );

    Ok(())
}

#[laravel::test]
async fn the_status_only_moves_along_the_allowed_edges(_app: Application) -> laravel::Result<()> {
    let fixture = fixture().await?;

    for (from, to) in EDGES {
        let mut request = at(&fixture, from).await?;
        assert!(
            step_to(&fixture, &mut request, to).await?,
            "{from:?} -> {to:?} should be allowed"
        );
        assert_eq!(request.status, to);
        assert_eq!(SupportOperationApproval::find_or_fail(request.id).await?.status, to);
    }

    // Every other move is refused by the application and, apart from it, by the database.
    for from in ALL {
        let request = at(&fixture, from).await?;
        for to in ALL {
            if EDGES.contains(&(from, to)) {
                continue;
            }
            let mut attempt = request.clone();
            assert!(
                attempt.advance(from, to).await.is_err(),
                "{from:?} -> {to:?} was not refused by the application"
            );
            assert_eq!(SupportOperationApproval::find_or_fail(request.id).await?.status, from);
            assert!(
                refused(format!(
                    "UPDATE support_operation_approvals SET status = '{}' WHERE id = {}",
                    status_name(to),
                    request.id
                ))
                .await,
                "{from:?} -> {to:?} was not refused by the database"
            );
        }
    }

    // A request that is no longer where the caller thought it was is a plain `false`.
    let mut moved = at(&fixture, Pending).await?;
    let mut stale = moved.clone();
    assert!(step_to(&fixture, &mut moved, Approved).await?);
    assert!(!step_to(&fixture, &mut stale, Rejected).await?);
    assert_eq!(SupportOperationApproval::find_or_fail(moved.id).await?.status, Approved);

    Ok(())
}

#[laravel::test]
async fn two_concurrent_advances_from_pending_to_approved_only_one_wins(_app: Application) -> laravel::Result<()> {
    let fixture = fixture().await?;
    let request = at(&fixture, Pending).await?;
    let second = User::factory().create().await?;
    let (mut first_try, mut second_try) = (request.clone(), request.clone());
    first_try.approver_id = Some(fixture.approver.id);
    first_try.decided_at = Some(laravel::now().timestamp());
    second_try.approver_id = Some(second.id);
    second_try.decided_at = Some(laravel::now().timestamp());

    let (a, b) = tokio::join!(
        first_try.advance(Pending, Approved),
        second_try.advance(Pending, Approved)
    );
    let (a, b) = (a?, b?);

    assert!(a ^ b, "exactly one approval wins, got {a} and {b}");
    let stored = SupportOperationApproval::find_or_fail(request.id).await?;
    assert_eq!(stored.status, Approved);
    let winner = if a { fixture.approver.id } else { second.id };
    assert_eq!(stored.approver_id, Some(winner));

    Ok(())
}

#[laravel::test]
async fn an_approver_cannot_be_the_requester_by_a_database_check(_app: Application) -> laravel::Result<()> {
    let fixture = fixture().await?;
    let request = at(&fixture, Pending).await?;
    let requester = fixture.requester.id;

    assert!(
        refused(format!(
            "UPDATE support_operation_approvals SET status = 'approved', approver_id = {requester}, decided_at = now() WHERE id = {}",
            request.id
        ))
        .await,
        "the requester approved their own request"
    );

    let mut own = request.clone();
    own.approver_id = Some(requester);
    own.decided_at = Some(laravel::now().timestamp());
    assert!(own.advance(Pending, Approved).await.is_err());
    assert_eq!(
        SupportOperationApproval::find_or_fail(request.id).await?.status,
        Pending
    );

    Ok(())
}

#[laravel::test]
async fn a_rejection_needs_a_reason_and_only_a_rejection_has_one(_app: Application) -> laravel::Result<()> {
    let fixture = fixture().await?;
    let approver = fixture.approver.id;

    for note in ["NULL", "''", "'   '"] {
        let request = at(&fixture, Pending).await?;
        assert!(
            refused(format!(
                "UPDATE support_operation_approvals SET status = 'rejected', approver_id = {approver}, decided_at = now(), decision_note = {note} WHERE id = {}",
                request.id
            ))
            .await,
            "a rejection without a reason ({note}) was kept"
        );
    }
    // An approval with a note is not a rejection.
    let request = at(&fixture, Pending).await?;
    assert!(
        refused(format!(
            "UPDATE support_operation_approvals SET status = 'approved', approver_id = {approver}, decided_at = now(), decision_note = 'catatan' WHERE id = {}",
            request.id
        ))
        .await
    );
    // A note on a request that is not decided at all.
    let request = at(&fixture, Pending).await?;
    assert!(
        refused(format!(
            "UPDATE support_operation_approvals SET status = 'cancelled', decision_note = 'catatan' WHERE id = {}",
            request.id
        ))
        .await
    );
    // And a proper rejection is kept.
    let mut request = at(&fixture, Pending).await?;
    assert!(step_to(&fixture, &mut request, Rejected).await?);
    assert_eq!(
        SupportOperationApproval::find_or_fail(request.id)
            .await?
            .decision_note
            .as_deref(),
        Some("Bukan peran yang diminta tiket")
    );

    Ok(())
}

#[laravel::test]
async fn a_decision_is_only_made_on_a_pending_row(_app: Application) -> laravel::Result<()> {
    let fixture = fixture().await?;
    let approver = fixture.approver.id;

    // Approved is decided: a second decision, or a change of who decided, is not allowed.
    let request = at(&fixture, Approved).await?;
    let another = User::factory().create().await?;
    for sql in [
        format!(
            "UPDATE support_operation_approvals SET approver_id = {} WHERE id = {}",
            another.id, request.id
        ),
        format!(
            "UPDATE support_operation_approvals SET decided_at = now() + interval '1 hour' WHERE id = {}",
            request.id
        ),
        format!(
            "UPDATE support_operation_approvals SET status = 'rejected', decision_note = 'berubah pikiran' WHERE id = {}",
            request.id
        ),
    ] {
        assert!(refused(sql.clone()).await, "the database allowed: {sql}");
    }
    // A cancelled or expired row cannot be decided either, even with a complete decision.
    for over in [Cancelled, Expired] {
        let request = at(&fixture, over).await?;
        assert!(
            refused(format!(
                "UPDATE support_operation_approvals SET status = 'approved', approver_id = {approver}, decided_at = now() WHERE id = {}",
                request.id
            ))
            .await,
            "{over:?} was decided"
        );
    }
    // A decision cannot be slipped into a move that is not one.
    let request = at(&fixture, Pending).await?;
    assert!(
        refused(format!(
            "UPDATE support_operation_approvals SET status = 'cancelled', approver_id = {approver}, decided_at = now() WHERE id = {}",
            request.id
        ))
        .await,
        "a cancellation carried a decision"
    );
    // Whoever decided is named with the time they did, or neither.
    let request = at(&fixture, Pending).await?;
    assert!(
        refused(format!(
            "UPDATE support_operation_approvals SET status = 'approved', approver_id = {approver} WHERE id = {}",
            request.id
        ))
        .await
    );

    Ok(())
}

#[laravel::test]
async fn a_used_approval_stays_used(_app: Application) -> laravel::Result<()> {
    let fixture = fixture().await?;
    let used = at(&fixture, Used).await?;
    assert!(used.used_at.is_some());

    for to in ALL {
        let mut attempt = used.clone();
        assert!(attempt.advance(Used, to).await.is_err(), "Used -> {to:?}");
        assert!(
            refused(format!(
                "UPDATE support_operation_approvals SET status = '{}' WHERE id = {}",
                status_name(to),
                used.id
            ))
            .await,
            "Used -> {to:?} was not refused by the database"
        );
    }
    assert!(
        refused(format!(
            "UPDATE support_operation_approvals SET used_at = NULL WHERE id = {}",
            used.id
        ))
        .await
    );
    assert_eq!(SupportOperationApproval::find_or_fail(used.id).await?.status, Used);

    // Only an approved row is used, and the mark and the status come together.
    let pending = at(&fixture, Pending).await?;
    assert!(
        refused(format!(
            "UPDATE support_operation_approvals SET status = 'used', used_at = now() WHERE id = {}",
            pending.id
        ))
        .await,
        "a pending request was used"
    );
    let approved = at(&fixture, Approved).await?;
    assert!(
        refused(format!(
            "UPDATE support_operation_approvals SET status = 'used' WHERE id = {}",
            approved.id
        ))
        .await,
        "used without saying when"
    );
    assert!(
        refused(format!(
            "UPDATE support_operation_approvals SET status = 'cancelled', used_at = now() WHERE id = {}",
            approved.id
        ))
        .await,
        "a cancelled one was marked used"
    );

    Ok(())
}

#[laravel::test]
async fn the_lifetime_is_bounded_by_the_table(_app: Application) -> laravel::Result<()> {
    let fixture = fixture().await?;
    let (tenant, requester) = (fixture.tenant.id, fixture.requester.id);
    let hash = params_sha256(&params());
    let insert = |expires: &str| {
        format!(
            "INSERT INTO support_operation_approvals (tenant_id, requester_id, operation, params, params_sha256, ticket, reason, risk, status, expires_at)
             VALUES ({tenant}, {requester}, 'employees.role.add', '{{\"employee_number\":\"E-001\",\"role\":\"hr_manager\"}}', '{hash}', 'TKT-700', '{REASON}', 'high', 'pending', {expires})"
        )
    };

    // Four hours, and up to the day, are fine.
    for fine in ["now() + interval '4 hours'", "now() + interval '23 hours'"] {
        assert!(!refused(insert(fine)).await, "refused: {fine}");
    }
    for bad in [
        "now() - interval '1 minute'",
        "now() + interval '25 hours'",
        "now() + interval '30 days'",
    ] {
        assert!(refused(insert(bad)).await, "allowed: {bad}");
    }

    Ok(())
}

#[laravel::test]
async fn a_request_starts_pending_and_is_shaped_as_a_request(_app: Application) -> laravel::Result<()> {
    let fixture = fixture().await?;
    let (tenant, requester) = (fixture.tenant.id, fixture.requester.id);
    let hash = params_sha256(&params());
    let row = |operation: &str, hash: &str, ticket: &str, reason: &str, risk: &str, status: &str, more: &str| {
        format!(
            "INSERT INTO support_operation_approvals (tenant_id, requester_id, operation, params, params_sha256, ticket, reason, risk, status, expires_at{})
             VALUES ({tenant}, {requester}, '{operation}', '{{}}', '{hash}', '{ticket}', '{reason}', '{risk}', '{status}', now() + interval '4 hours'{})",
            if more.is_empty() { "" } else { ", approver_id, decided_at" },
            if more.is_empty() { String::new() } else { format!(", {}, now()", fixture.approver.id) }
        )
    };

    assert!(!refused(row("employees.role.add", &hash, "TKT-1", REASON, "high", "pending", "")).await);
    for (label, sql) in [
        (
            "an operation that is no name",
            row("Employees Role", &hash, "TKT-1", REASON, "high", "pending", ""),
        ),
        (
            "a hash that is no hash",
            row("employees.role.add", "xyz", "TKT-1", REASON, "high", "pending", ""),
        ),
        (
            "an upper-case hash",
            row(
                "employees.role.add",
                &hash.to_uppercase(),
                "TKT-1",
                REASON,
                "high",
                "pending",
                "",
            ),
        ),
        (
            "no ticket",
            row("employees.role.add", &hash, "  ", REASON, "high", "pending", ""),
        ),
        (
            "a reason that is too short",
            row(
                "employees.role.add",
                &hash,
                "TKT-1",
                "terlalu pendek",
                "high",
                "pending",
                "",
            ),
        ),
        (
            "a reason that is too long",
            row(
                "employees.role.add",
                &hash,
                "TKT-1",
                &"a".repeat(1001),
                "high",
                "pending",
                "",
            ),
        ),
        (
            "a risk nobody knows",
            row("employees.role.add", &hash, "TKT-1", REASON, "extreme", "pending", ""),
        ),
        (
            "a status nobody knows",
            row("employees.role.add", &hash, "TKT-1", REASON, "high", "waiting", ""),
        ),
        (
            "an approved row from the start",
            row(
                "employees.role.add",
                &hash,
                "TKT-1",
                REASON,
                "high",
                "approved",
                "decided",
            ),
        ),
        (
            "a pending row already decided",
            row(
                "employees.role.add",
                &hash,
                "TKT-1",
                REASON,
                "high",
                "pending",
                "decided",
            ),
        ),
        (
            "a used row from the start",
            row("employees.role.add", &hash, "TKT-1", REASON, "high", "used", "decided"),
        ),
    ] {
        assert!(refused(sql).await, "the database kept {label}");
    }

    Ok(())
}
