//! The platform's record of named operations it ordered a tenant's application to carry out. Who
//! ordered what, with which parameters and for which ticket must stay as the database says; so these
//! go to the table's own triggers and constraints, and to the one function that finishes a row.

use app::models::{
    ApprovalStatus, OperationRisk, OperationStatus, SupportOperation, SupportOperationApproval, Tenant, User,
};
use laravel::db;
use laravel::db::Json;
use laravel::db::sqlx::AssertSqlSafe;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::json;

use OperationStatus::{Failed, Issued, Refused, Succeeded, Unknown};

const FINAL: [OperationStatus; 4] = [Succeeded, Refused, Failed, Unknown];
const HASH: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

struct Fixture {
    tenant: Tenant,
    operator: User,
    approver: User,
}

async fn fixture() -> laravel::Result<Fixture> {
    let operator = User::factory().create().await?;
    let approver = User::factory().create().await?;
    let tenant = create!(Tenant {
        name: "PT Maju Jaya",
        slug: "maju-jaya"
    })
    .await?;

    Ok(Fixture {
        tenant,
        operator,
        approver,
    })
}

async fn order(fixture: &Fixture, jti: &str) -> laravel::Result<SupportOperation> {
    create!(SupportOperation {
        tenant_id: fixture.tenant.id,
        operator_id: fixture.operator.id,
        operation: "employees.role.remove",
        params: Json(json!({ "employee_number": "E-001", "role": "hr_officer" })),
        params_sha256: HASH,
        ticket: "TKT-200",
        reason: "Karyawan pindah divisi dan tidak lagi mengelola cuti",
        risk: OperationRisk::Medium,
        jti: jti,
        expires_at: laravel::now().plus(5.minutes()).timestamp(),
        status: Issued,
    })
    .await
}

/// A request for an agreement that the fixture's approver has agreed to, so that an operation may name it.
async fn agreed(fixture: &Fixture) -> laravel::Result<SupportOperationApproval> {
    let mut request = create!(SupportOperationApproval {
        tenant_id: fixture.tenant.id,
        requester_id: fixture.operator.id,
        operation: "employees.role.add",
        params: Json(json!({})),
        params_sha256: HASH,
        ticket: "TKT-2",
        reason: "Alasan yang cukup panjang untuk lolos",
        risk: OperationRisk::High,
        status: ApprovalStatus::Pending,
        expires_at: laravel::now().plus(4.hours()).timestamp(),
    })
    .await?;
    request.approver_id = Some(fixture.approver.id);
    request.decided_at = Some(laravel::now().timestamp());
    assert!(
        request
            .advance(ApprovalStatus::Pending, ApprovalStatus::Approved)
            .await?
    );

    Ok(request)
}

/// Whether the database refused the SQL for what the table promises, rather than for a typing
/// mistake in the test. It runs in its own transaction, because a refusal would otherwise end the
/// test's own.
async fn refused(sql: String) -> bool {
    const REASONS: [&str; 9] = [
        "is append-only",
        "keeps what was ordered",
        "only changes by finishing",
        "cannot change",
        "starts as an order",
        "violates check constraint",
        "violates unique constraint",
        "value too long for type",
        "violates foreign key constraint",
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
async fn an_operation_row_cannot_be_deleted_or_truncated(_app: Application) -> laravel::Result<()> {
    let fixture = fixture().await?;
    let row = order(&fixture, "jti-delete").await?;

    for sql in [
        format!("DELETE FROM support_operations WHERE id = {}", row.id),
        "DELETE FROM support_operations".to_owned(),
        "TRUNCATE support_operations".to_owned(),
    ] {
        assert!(refused(sql.clone()).await, "the database allowed: {sql}");
    }

    assert_eq!(SupportOperation::find_or_fail(row.id).await?.status, Issued);

    Ok(())
}

#[laravel::test]
async fn identity_columns_never_change(_app: Application) -> laravel::Result<()> {
    let fixture = fixture().await?;
    let row = order(&fixture, "jti-identity").await?;
    let (id, other) = (row.id, fixture.approver.id);

    for change in [
        format!("tenant_id = {}", row.tenant_id + 1000),
        format!("operator_id = {other}"),
        "operation = 'employees.role.add'".to_owned(),
        "params = '{\"employee_number\":\"E-002\",\"role\":\"hr_manager\"}'".to_owned(),
        format!("params_sha256 = '{}'", "f".repeat(64)),
        "ticket = 'TKT-999'".to_owned(),
        "reason = 'Alasan lain yang cukup panjang untuk lolos pemeriksaan'".to_owned(),
        "risk = 'low'".to_owned(),
        "jti = 'jti-lain'".to_owned(),
        "expires_at = now() + interval '30 days'".to_owned(),
        "created_at = now() - interval '1 day'".to_owned(),
        format!("approval_id = {other}"),
        format!("approver_id = {other}"),
        format!("id = {}", id + 1000),
    ] {
        let sql = format!("UPDATE support_operations SET {change} WHERE id = {id}");
        assert!(refused(sql.clone()).await, "the database allowed: {sql}");
    }

    // Not even in the same statement that finishes the row.
    let sql = format!(
        "UPDATE support_operations SET status = 'succeeded', finished_at = now(), ticket = 'TKT-999' WHERE id = {id}"
    );
    assert!(refused(sql).await, "a finish that also rewrote the ticket");

    let kept = SupportOperation::find_or_fail(id).await?;
    assert_eq!(kept.ticket, "TKT-200");
    assert_eq!(kept.operation, "employees.role.remove");
    assert_eq!(kept.status, Issued);
    assert_eq!(kept.params.0["role"], "hr_officer");

    Ok(())
}

#[laravel::test]
async fn an_operation_finishes_once_and_is_then_frozen(_app: Application) -> laravel::Result<()> {
    let fixture = fixture().await?;

    for (number, status) in FINAL.into_iter().enumerate() {
        let mut row = order(&fixture, &format!("jti-final-{number}")).await?;
        assert!(!row.is_finished());

        assert!(row.finish(status, Some(200), Some("ok"), Some("Selesai")).await?);
        assert_eq!(row.status, status);
        assert!(row.is_finished());
        let stored = SupportOperation::find_or_fail(row.id).await?;
        assert_eq!(stored.status, status);
        assert!(stored.finished_at.is_some());
        assert_eq!(stored.http_status, Some(200));
        assert_eq!(stored.outcome_code.as_deref(), Some("ok"));

        // It does not move back, and it does not move to another end.
        for to in [Issued].into_iter().chain(FINAL) {
            let mut again = stored.clone();
            assert!(
                !again.finish(to, None, None, None).await.unwrap_or(false),
                "{status:?} -> {to:?} was allowed by the application"
            );
            assert!(
                refused(format!(
                    "UPDATE support_operations SET status = '{}', finished_at = now() WHERE id = {}",
                    name(to),
                    row.id
                ))
                .await,
                "{status:?} -> {to:?} was allowed by the database"
            );
        }
        // And nothing else of it, once it is over.
        assert!(
            refused(format!(
                "UPDATE support_operations SET outcome_message = 'diubah' WHERE id = {}",
                row.id
            ))
            .await
        );
        assert_eq!(SupportOperation::find_or_fail(row.id).await?.status, status);
    }

    Ok(())
}

#[laravel::test]
async fn a_row_is_issued_until_it_finishes_and_says_so_consistently(_app: Application) -> laravel::Result<()> {
    let fixture = fixture().await?;
    let row = order(&fixture, "jti-shape").await?;
    let id = row.id;

    for sql in [
        // A final status needs the time it ended, and the time needs a final status.
        format!("UPDATE support_operations SET status = 'succeeded' WHERE id = {id}"),
        format!("UPDATE support_operations SET finished_at = now() WHERE id = {id}"),
        // It cannot stay issued while carrying an outcome.
        format!("UPDATE support_operations SET outcome_code = 'ok' WHERE id = {id}"),
        format!("UPDATE support_operations SET http_status = 200 WHERE id = {id}"),
        // Nor can it end with a made-up status.
        format!("UPDATE support_operations SET status = 'done', finished_at = now() WHERE id = {id}"),
        // A message is cut at 255 characters.
        format!(
            "UPDATE support_operations SET status = 'failed', finished_at = now(), outcome_message = repeat('x', 256) WHERE id = {id}"
        ),
        // An HTTP status is one.
        format!(
            "UPDATE support_operations SET status = 'failed', finished_at = now(), http_status = 99 WHERE id = {id}"
        ),
        format!(
            "UPDATE support_operations SET status = 'failed', finished_at = now(), http_status = 600 WHERE id = {id}"
        ),
    ] {
        assert!(refused(sql.clone()).await, "the database allowed: {sql}");
    }
    assert_eq!(SupportOperation::find_or_fail(id).await?.status, Issued);

    let mut timed_out = row.clone();
    assert!(
        timed_out.finish(Unknown, None, None, None).await?,
        "no reply at all is a finish"
    );

    Ok(())
}

#[laravel::test]
async fn a_row_is_born_issued_and_carries_what_was_asked(_app: Application) -> laravel::Result<()> {
    let fixture = fixture().await?;
    let (tenant, operator) = (fixture.tenant.id, fixture.operator.id);
    let insert = |extra: &str| {
        format!(
            "INSERT INTO support_operations
                (tenant_id, operator_id, operation, params, params_sha256, ticket, reason, risk, jti, expires_at, status)
             VALUES ({tenant}, {operator}, 'employees.role.remove', '{{}}', '{HASH}', 'TKT-1',
                     'Alasan yang cukup panjang untuk lolos', 'medium', 'jti-insert', now() + interval '5 minutes', 'issued'){extra}"
        )
    };
    // The control: what the checks below vary is valid as it stands.
    assert!(!refused(insert("")).await, "the baseline row should be accepted");

    let shaped = |column: &str, value: &str| insert("").replace("'jti-insert'", "'jti-other'").replace(column, value);
    for sql in [
        shaped("'employees.role.remove'", "'Employees Role'"),
        shaped("'employees.role.remove'", "''"),
        shaped("'TKT-1'", "''"),
        shaped("'TKT-1'", &format!("'{}'", "t".repeat(121))),
        shaped("'Alasan yang cukup panjang untuk lolos'", "'terlalu pendek'"),
        shaped(
            "'Alasan yang cukup panjang untuk lolos'",
            &format!("'{}'", "a".repeat(1001)),
        ),
        shaped("'medium'", "'extreme'"),
        shaped(&format!("'{HASH}'"), "'bukan-hash'"),
        shaped("'issued'", "'succeeded'"),
        shaped("now() + interval '5 minutes'", "now() - interval '1 minute'"),
        shaped("now() + interval '5 minutes'", "now() + interval '2 hours'"),
    ] {
        assert!(refused(sql.clone()).await, "the database allowed: {sql}");
    }

    Ok(())
}

#[laravel::test]
async fn the_jti_is_unique(_app: Application) -> laravel::Result<()> {
    let fixture = fixture().await?;
    order(&fixture, "jti-same").await?;

    assert!(order(&fixture, "jti-same").await.is_err(), "one token, two rows");
    assert!(order(&fixture, "jti-another").await.is_ok());

    Ok(())
}

#[laravel::test]
async fn an_approval_can_back_only_one_operation(_app: Application) -> laravel::Result<()> {
    let fixture = fixture().await?;
    let with_approval = |jti: &str, approval: u64, approver: u64| {
        let (tenant, operator) = (fixture.tenant.id, fixture.operator.id);
        format!(
            "INSERT INTO support_operations
                (tenant_id, operator_id, operation, params, params_sha256, ticket, reason, risk, approval_id, approver_id,
                 jti, expires_at, status)
             VALUES ({tenant}, {operator}, 'employees.role.add', '{{}}', '{HASH}', 'TKT-2',
                     'Alasan yang cukup panjang untuk lolos', 'high', {approval}, {approver}, '{jti}',
                     now() + interval '5 minutes', 'issued')"
        )
    };
    let approver = fixture.approver.id;
    let (first, second) = (agreed(&fixture).await?.id, agreed(&fixture).await?.id);

    assert!(!refused(with_approval("jti-approved-1", first, approver)).await);
    assert!(
        refused(with_approval("jti-approved-2", first, approver)).await,
        "one approval backed a second operation"
    );
    assert!(!refused(with_approval("jti-approved-3", second, approver)).await);

    // Rows without an approval are not one approval however many there are.
    order(&fixture, "jti-plain-1").await?;
    order(&fixture, "jti-plain-2").await?;

    // An approval names who gave it, and it is not the person who asked.
    let third = agreed(&fixture).await?.id;
    assert!(
        refused(with_approval("jti-self", third, fixture.operator.id)).await,
        "the operator approved their own operation"
    );
    let (tenant, operator) = (fixture.tenant.id, fixture.operator.id);
    let fourth = agreed(&fixture).await?.id;
    let without_approver = format!(
        "INSERT INTO support_operations
            (tenant_id, operator_id, operation, params, params_sha256, ticket, reason, risk, approval_id,
             jti, expires_at, status)
         VALUES ({tenant}, {operator}, 'employees.role.add', '{{}}', '{HASH}', 'TKT-2',
                 'Alasan yang cukup panjang untuk lolos', 'high', {fourth}, 'jti-nobody',
                 now() + interval '5 minutes', 'issued')"
    );
    assert!(refused(without_approver).await, "an approval nobody gave");

    Ok(())
}

fn name(status: OperationStatus) -> &'static str {
    match status {
        Issued => "issued",
        Succeeded => "succeeded",
        Refused => "refused",
        Failed => "failed",
        Unknown => "unknown",
    }
}

/// S4-F5: `approval_id` names a request that exists. A number that no request has was never an
/// agreement.
#[laravel::test]
async fn an_operation_cannot_name_an_approval_that_does_not_exist(_app: Application) -> laravel::Result<()> {
    let fixture = fixture().await?;
    let (tenant, operator, approver) = (fixture.tenant.id, fixture.operator.id, fixture.approver.id);
    let with_approval = format!(
        "INSERT INTO support_operations
            (tenant_id, operator_id, operation, params, params_sha256, ticket, reason, risk, approval_id, approver_id,
             jti, expires_at, status)
         VALUES ({tenant}, {operator}, 'employees.role.add', '{{}}', '{HASH}', 'TKT-2',
                 'Alasan yang cukup panjang untuk lolos', 'high', 424242, {approver}, 'jti-orphan',
                 now() + interval '5 minutes', 'issued')"
    );

    assert!(
        refused(with_approval).await,
        "an operation named an approval nobody made"
    );
    assert_eq!(SupportOperation::query().count().await?, 0);

    Ok(())
}
