//! Changes to a tenant's data as people reach them: who may propose, who sees the queue and the
//! preview, and that a decision carries the hash of what the person was shown.

use app::actions::tenants;
use app::models::{ChangeStatus, SupportChangeRequest, SupportMode, SupportRole, SupportSession, Tenant, User};
use app::tenancy::migrator::TenantMigrations;
use app::tenancy::support::{changes, session};
use app::tenancy::{self};
use laravel::db::sqlx::AssertSqlSafe;
use laravel::testing::prelude::*;
use serde_json::json;

const SECRET: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
const RENAME: &str = "UPDATE hrms.departments SET name = 'Baru' WHERE code IN ('A', 'B')";

fn app_with_hrms() -> Application {
    app::testing::configure()
        .with_services(|app| {
            app.instance(TenantMigrations::bundled());
        })
        .create()
}

async fn person(role: Option<SupportRole>) -> laravel::Result<User> {
    let mut factory = User::factory().with_two_factor(SECRET);
    if let Some(role) = role {
        factory = factory.support(role);
    }
    let user = factory.create().await?;

    User::find_or_fail(user.id).await
}

/// A person who has just proved themselves with a code, so that a change is accepted.
fn proof() -> serde_json::Value {
    json!({ "auth_time": laravel::now().timestamp().as_second() })
}

/// A tenant whose database has departments `A`, `B` and `C`, and an employee with a private address.
async fn tenant_with_departments(slug: &str) -> laravel::Result<Tenant> {
    let owner = person(None).await?;
    let tenant = tenants::create(&owner, slug, slug).await?;
    tenants::activate(&tenant, "hrms").await?;
    let tenant = Tenant::find_or_fail(tenant.id).await?;
    tenancy::admin(Some(tenant.database_name.as_deref().unwrap()))?
        .query(AssertSqlSafe(
            "INSERT INTO hrms.departments (tenant_id, code, name, created_at, updated_at)
             VALUES (1, 'A', 'Lama A', '2026-01-01', '2026-01-01'), (1, 'B', 'Lama B', '2026-01-01', '2026-01-01'),
                    (1, 'C', 'Lama C', '2026-01-01', '2026-01-01');
             INSERT INTO hrms.employees (tenant_id, employee_number, full_name, email, status, created_at, updated_at)
             VALUES (1, 'E-1', 'Budi', 'rahasia-budi@contoh.test', 'active', '2026-01-01', '2026-01-01')"
                .to_owned(),
        ))
        .unprepared()
        .await?;

    Ok(tenant)
}

async fn open(operator: &User, tenant: &Tenant) -> laravel::Result<SupportSession> {
    session::open(
        operator,
        tenant,
        "TKT-400",
        "Memperbaiki nama departemen",
        SupportMode::Ro,
    )
    .await
}

async fn proposed_by(operator: &User, tenant: &Tenant) -> laravel::Result<SupportChangeRequest> {
    let session = open(operator, tenant).await?;
    let request = changes::propose(&session, operator, RENAME).await?;
    assert_eq!(request.status, ChangeStatus::Previewed, "{:?}", request.failure);

    Ok(request)
}

fn proposals_of(session: &SupportSession) -> String {
    format!("/superadmin/support-sessions/{}/changes", session.id)
}

fn change(request: &SupportChangeRequest) -> String {
    format!("/superadmin/support-changes/{}", request.id)
}

#[laravel::test(app = app_with_hrms)]
async fn only_support_operators_can_propose(app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_departments("maju-jaya").await?;
    let operator = person(Some(SupportRole::Operator)).await?;
    let session = open(&operator, &tenant).await?;
    let body = json!({ "sql": RENAME });

    app.post(proposals_of(&session))
        .json(body.clone())
        .await
        .assert_status(401);
    let plain = person(None).await?;
    let superadmin = User::factory().with_two_factor(SECRET).superadmin().create().await?;
    let superadmin = User::find_or_fail(superadmin.id).await?;
    let colleague = person(Some(SupportRole::Operator)).await?;
    for who in [&plain, &superadmin] {
        app.post(proposals_of(&session))
            .acting_as(who)
            .with_session(proof())
            .json(body.clone())
            .await
            .assert_not_found();
    }
    // Another operator's session is not theirs to propose on.
    app.post(proposals_of(&session))
        .acting_as(&colleague)
        .with_session(proof())
        .json(body.clone())
        .await
        .assert_not_found();
    // A change needs the code like every other change in the panel.
    app.post(proposals_of(&session))
        .acting_as(&operator)
        .json(body.clone())
        .await
        .assert_invalid(&["code"]);
    assert_eq!(SupportChangeRequest::query().count().await?, 0);

    // What the guard turns down is told to the person, and makes no request.
    app.post(proposals_of(&session))
        .acting_as(&operator)
        .with_session(proof())
        .json(json!({ "sql": "UPDATE hrms.departments SET name = 'x'" }))
        .await
        .assert_invalid(&["sql"]);
    app.post(proposals_of(&session))
        .acting_as(&operator)
        .with_session(proof())
        .json(json!({ "sql": "" }))
        .await
        .assert_invalid(&["sql"]);
    assert_eq!(SupportChangeRequest::query().count().await?, 0);

    let sent = app
        .post(proposals_of(&session))
        .acting_as(&operator)
        .with_session(proof())
        .json(body)
        .await;
    sent.assert_redirect();
    let request = SupportChangeRequest::query().first_or_fail().await?;
    assert_eq!(request.proposer_id, operator.id);
    assert_eq!(request.status, ChangeStatus::Previewed, "{:?}", request.failure);
    sent.assert_redirect_to(change(&request));

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn only_approvers_see_the_queue_and_never_their_own_proposals(app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_departments("maju-jaya").await?;
    let operator = person(Some(SupportRole::Operator)).await?;
    let approver = person(Some(SupportRole::Approver)).await?;
    let theirs = proposed_by(&operator, &tenant).await?;
    let own = proposed_by(&approver, &tenant).await?;

    for who in [&operator, &person(None).await?] {
        let answer = app.get("/superadmin/support-changes").acting_as(who).await;
        if who.id == operator.id {
            answer.assert_forbidden();
        } else {
            answer.assert_not_found();
        }
    }

    let own_id = json!(own.id);
    app.get("/superadmin/support-changes")
        .acting_as(&approver)
        .await
        .assert_inertia()
        .component("superadmin/SupportChanges")
        .has_count("queue", 1)
        .equals("queue.0.id", theirs.id)
        .equals("queue.0.table", "departments")
        .equals("queue.0.rows", 2)
        .satisfies("queue", move |queue: serde_json::Value| {
            // An approver's own proposal is not theirs to decide.
            queue
                .as_array()
                .is_some_and(|rows| rows.iter().all(|row| row["id"] != own_id))
        });

    // One that is over, or was already decided, leaves the queue.
    changes::cancel(theirs.id, &operator).await?;
    app.get("/superadmin/support-changes")
        .acting_as(&approver)
        .await
        .assert_inertia()
        .has_count("queue", 0);

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn the_decision_must_carry_the_hash_that_was_shown(app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_departments("maju-jaya").await?;
    let operator = person(Some(SupportRole::Operator)).await?;
    let approver = person(Some(SupportRole::Approver)).await?;
    let request = proposed_by(&operator, &tenant).await?;
    let path = format!("{}/decision", change(&request));
    let decide = |body: serde_json::Value| app.post(&path).acting_as(&approver).with_session(proof()).json(body);

    decide(json!({ "decision": "approve" }))
        .await
        .assert_invalid(&["seen_hash"]);
    decide(json!({ "decision": "approve", "seen_hash": "" }))
        .await
        .assert_invalid(&["seen_hash"]);
    decide(json!({ "decision": "tidak-tahu" }))
        .await
        .assert_invalid(&["decision"]);
    decide(json!({ "decision": "reject" }))
        .await
        .assert_invalid(&["reason"]);
    assert_eq!(
        SupportChangeRequest::find_or_fail(request.id).await?.status,
        ChangeStatus::Previewed
    );

    // The code is asked for like in every other change.
    app.post(&path)
        .acting_as(&approver)
        .json(json!({ "decision": "approve", "seen_hash": request.preview_hash }))
        .await
        .assert_invalid(&["code"]);
    // A plain operator, and the proposer, may not decide.
    app.post(&path)
        .acting_as(&operator)
        .with_session(proof())
        .json(json!({ "decision": "approve", "seen_hash": request.preview_hash }))
        .await
        .assert_forbidden();
    assert_eq!(
        SupportChangeRequest::find_or_fail(request.id).await?.status,
        ChangeStatus::Previewed
    );

    let approved = decide(json!({ "decision": "approve", "seen_hash": request.preview_hash })).await;
    approved.assert_redirect_to(change(&request));
    let said = approved
        .session("status")
        .and_then(|status| status.as_str())
        .unwrap_or_default();
    assert!(said.starts_with("Disetujui"), "{said}");
    assert!(!said.contains("worker"), "{said}");
    let done = SupportChangeRequest::find_or_fail(request.id).await?;
    assert_eq!(done.status, ChangeStatus::Executed, "{:?}", done.failure);
    assert_eq!(done.approver_id, Some(approver.id));

    // And a rejection is for a reason, once.
    let second = proposed_by(&operator, &tenant).await?;
    app.post(format!("{}/decision", change(&second)))
        .acting_as(&approver)
        .with_session(proof())
        .json(json!({ "decision": "reject", "reason": "Bukan departemen yang diminta tiket" }))
        .await
        .assert_redirect();
    let rejected = SupportChangeRequest::find_or_fail(second.id).await?;
    assert_eq!(rejected.status, ChangeStatus::Rejected);
    assert_eq!(
        rejected.decision_note.as_deref(),
        Some("Bukan departemen yang diminta tiket")
    );

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn a_stale_hash_is_refused_with_a_clear_message(app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_departments("maju-jaya").await?;
    let operator = person(Some(SupportRole::Operator)).await?;
    let approver = person(Some(SupportRole::Approver)).await?;
    let request = proposed_by(&operator, &tenant).await?;

    let refused = app
        .post(format!("{}/decision", change(&request)))
        .acting_as(&approver)
        .with_session(proof())
        .json(json!({ "decision": "approve", "seen_hash": "0".repeat(64) }))
        .await;

    refused.assert_invalid(&["seen_hash"]);
    refused.assert_json_path("errors.seen_hash.0", changes::ChangeRefusal::HashChanged.message());
    assert!(
        changes::ChangeRefusal::HashChanged
            .message()
            .contains("Pratinjau berubah")
    );
    assert_eq!(
        SupportChangeRequest::find_or_fail(request.id).await?.status,
        ChangeStatus::Previewed
    );

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn an_operator_cannot_read_another_tenants_preview(app: Application) -> laravel::Result<()> {
    let first = tenant_with_departments("maju-jaya").await?;
    let second = tenant_with_departments("pt-lain").await?;
    let (one, two) = (
        person(Some(SupportRole::Operator)).await?,
        person(Some(SupportRole::Operator)).await?,
    );
    let theirs = proposed_by(&one, &first).await?;
    let other = proposed_by(&two, &second).await?;

    app.get(change(&theirs)).acting_as(&one).await.assert_successful();
    app.get(change(&theirs)).acting_as(&two).await.assert_not_found();
    app.get(change(&other)).acting_as(&one).await.assert_not_found();
    app.get(change(&other))
        .acting_as(&person(None).await?)
        .await
        .assert_not_found();
    app.get("/superadmin/support-changes/9999999")
        .acting_as(&one)
        .await
        .assert_not_found();
    app.delete(change(&theirs))
        .acting_as(&two)
        .with_session(proof())
        .await
        .assert_not_found();
    assert_eq!(
        SupportChangeRequest::find_or_fail(theirs.id).await?.status,
        ChangeStatus::Previewed
    );

    // The proposer takes it back; it is gone from the queue and cannot be approved.
    app.delete(change(&theirs))
        .acting_as(&one)
        .with_session(proof())
        .await
        .assert_redirect();
    assert_eq!(
        SupportChangeRequest::find_or_fail(theirs.id).await?.status,
        ChangeStatus::Cancelled
    );

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn the_page_shows_row_count_table_and_hidden_sensitive_columns(app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_departments("maju-jaya").await?;
    let operator = person(Some(SupportRole::Operator)).await?;
    let approver = person(Some(SupportRole::Approver)).await?;
    let session = open(&operator, &tenant).await?;
    let request = changes::propose(
        &session,
        &operator,
        "UPDATE hrms.employees SET full_name = 'Budi Santoso' WHERE employee_number = 'E-1'",
    )
    .await?;
    assert_eq!(request.status, ChangeStatus::Previewed, "{:?}", request.failure);

    app.get(change(&request))
        .acting_as(&approver)
        .await
        .assert_inertia()
        .component("superadmin/SupportChanges")
        .equals("change.table", "employees")
        .equals("change.rows", 1)
        .equals("change.status", "previewed")
        .equals("change.kind", "update")
        .equals("change.ticket", "TKT-400")
        .equals("change.hash", request.preview_hash.clone().unwrap())
        .equals("preview.rows", 1)
        .equals("can_decide", true)
        .equals("can_cancel", false)
        .satisfies("preview", |preview: serde_json::Value| {
            let hidden = preview["hidden"].as_array().cloned().unwrap_or_default();
            let columns = preview["columns"].as_array().cloned().unwrap_or_default();

            !preview.to_string().contains("rahasia-budi")
                && hidden.contains(&json!("email"))
                && hidden.contains(&json!("phone"))
                && !columns.contains(&json!("email"))
        });

    // Its proposer sees it too, but cannot decide, and can take it back.
    app.get(change(&request))
        .acting_as(&operator)
        .await
        .assert_inertia()
        .equals("can_decide", false)
        .equals("can_cancel", true);
    let readings = app::models::SupportEvent::query()
        .filter(app::models::SupportEvent::change_request_id.eq(request.id))
        .get()
        .await?
        .iter()
        .filter(|event| event.kind.name() == "preview_seen")
        .count();
    assert_eq!(readings, 1, "the approver's reading is logged, the proposer's is not");

    // After the preview is gone from the cache, the page says what it knows without it.
    laravel::cache::forget(&changes::preview_key(request.id)).await?;
    app.get(change(&request))
        .acting_as(&approver)
        .await
        .assert_inertia()
        .equals("preview", json!(null))
        .equals("change.rows", 1);

    Ok(())
}
