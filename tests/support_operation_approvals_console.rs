//! The support team's pages for a second person's agreement to an operation: who may ask, who sees the
//! queue and a request, what a decision must carry, and who may take a request back or run it.

use app::actions::oauth;
use app::models::{
    ApplicationStatus, ApprovalStatus, AuditEvent, Membership, MembershipStatus, OperationStatus, Role,
    SupportOperation, SupportOperationApproval, SupportRole, Tenant, TenantApplication, TenantStatus, User,
};
use laravel::http::client::{self, HttpFake};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

const SECRET: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
const EVENTS: &str = "http://localhost:4001/api/sso-sas/events";
const PAGE: &str = "superadmin/SupportOperationApprovals";

async fn person(role: Option<SupportRole>) -> laravel::Result<User> {
    let mut factory = User::factory().with_two_factor(SECRET);
    if let Some(role) = role {
        factory = factory.support(role);
    }
    let user = factory.create().await?;

    User::find_or_fail(user.id).await
}

async fn tenant_named(slug: &str) -> laravel::Result<Tenant> {
    let tenant = create!(Tenant {
        name: format!("PT {slug}"),
        slug: slug,
        status: TenantStatus::Active,
        database_name: Some(format!("db_{}", slug.replace('-', "_"))),
    })
    .await?;
    create!(TenantApplication {
        tenant_id: tenant.id,
        app_code: "HRMS",
        status: ApplicationStatus::Active,
    })
    .await?;

    Ok(tenant)
}

async fn hrms() -> laravel::Result<()> {
    let (client, _) =
        oauth::register_client("HRMS", &["http://localhost:4001/callback".to_owned()], None, true).await?;
    let client = oauth::link_to_application(client, "hrms", None).await?;
    oauth::set_notification_uris(client, None, Some(EVENTS)).await?;

    Ok(())
}

fn hrms_accepts() -> HttpFake {
    client::fake().with(
        "localhost:4001/api/v1/hrms/support/operations/*",
        client::response().json(json!({
            "data": { "operation": "employees.role.add", "changed": true, "summary": "Peran ditambahkan." },
            "correlation_id": "sup-1",
        })),
    )
}

/// A person who has just proved themselves with a code, so that a change is accepted.
fn proof() -> Value {
    json!({ "auth_time": laravel::now().timestamp().as_second() })
}

fn asks_of(tenant: &Tenant) -> String {
    format!("/superadmin/tenants/{}/support-operation-approvals", tenant.slug)
}

fn one(request: &SupportOperationApproval) -> String {
    format!("/superadmin/support-operation-approvals/{}", request.id)
}

fn body() -> Value {
    json!({
        "operation": "employees.role.add",
        "ticket": "TKT-800",
        "reason": "Karyawan dipindahkan ke divisi SDM dan butuh peran baru",
        "params": { "employee_number": "E-001", "role": "hr_manager" },
    })
}

struct World {
    tenant: Tenant,
    requester: User,
    approver: User,
}

async fn world() -> laravel::Result<World> {
    hrms().await?;

    Ok(World {
        tenant: tenant_named("maju-jaya").await?,
        requester: person(Some(SupportRole::Operator)).await?,
        approver: person(Some(SupportRole::Approver)).await?,
    })
}

async fn ask(app: &Application, world: &World) -> laravel::Result<SupportOperationApproval> {
    app.post(asks_of(&world.tenant))
        .acting_as(&world.requester)
        .with_session(proof())
        .json(body())
        .await
        .assert_redirect();

    SupportOperationApproval::query()
        .order_by(SupportOperationApproval::id.desc())
        .first_or_fail()
        .await
}

async fn agreed(app: &Application, world: &World) -> laravel::Result<SupportOperationApproval> {
    let request = ask(app, world).await?;
    app.post(format!("{}/decision", one(&request)))
        .acting_as(&world.approver)
        .with_session(proof())
        .json(json!({ "decision": "approve", "seen_hash": request.params_sha256 }))
        .await
        .assert_redirect();

    SupportOperationApproval::find_or_fail(request.id).await
}

async fn status_of(request: &SupportOperationApproval) -> laravel::Result<ApprovalStatus> {
    Ok(SupportOperationApproval::find_or_fail(request.id).await?.status)
}

async fn audited(action: &str) -> laravel::Result<u64> {
    AuditEvent::query().filter(AuditEvent::action.eq(action)).count().await
}

#[laravel::test]
async fn only_support_operators_can_request_an_approval(app: Application) -> laravel::Result<()> {
    hrms().await?;
    let tenant = tenant_named("maju-jaya").await?;
    let plain = person(None).await?;
    let owner = person(None).await?;
    create!(Membership {
        tenant_id: tenant.id,
        user_id: Some(owner.id),
        email: owner.email.clone(),
        role: Role::Owner,
        status: MembershipStatus::Active,
    })
    .await?;
    let superadmin = User::factory().with_two_factor(SECRET).superadmin().create().await?;
    let superadmin = User::find_or_fail(superadmin.id).await?;
    let without = User::factory().support(SupportRole::Operator).create().await?;
    let without = User::find_or_fail(without.id).await?;

    for who in [&plain, &owner, &superadmin] {
        app.post(asks_of(&tenant))
            .acting_as(who)
            .with_session(proof())
            .json(body())
            .await
            .assert_not_found();
    }
    app.post(asks_of(&tenant)).json(body()).await.assert_status(401);
    app.post(asks_of(&tenant))
        .acting_as(&without)
        .with_session(proof())
        .json(body())
        .await
        .assert_redirect_to("/account");
    assert_eq!(SupportOperationApproval::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn a_request_needs_the_authenticator_code(app: Application) -> laravel::Result<()> {
    let world = world().await?;

    app.post(asks_of(&world.tenant))
        .acting_as(&world.requester)
        .json(body())
        .await
        .assert_invalid(&["code"]);

    assert_eq!(SupportOperationApproval::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn a_request_is_validated_and_only_for_operations_that_need_approval(app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let send = |change: &dyn Fn(&mut Value)| {
        let mut sent = body();
        change(&mut sent);

        app.post(asks_of(&world.tenant))
            .acting_as(&world.requester)
            .with_session(proof())
            .json(sent)
    };

    send(&|b| b["ticket"] = json!("")).await.assert_invalid(&["ticket"]);
    send(&|b| b["ticket"] = json!("T".repeat(121)))
        .await
        .assert_invalid(&["ticket"]);
    send(&|b| b["reason"] = json!("terlalu pendek"))
        .await
        .assert_invalid(&["reason"]);
    send(&|b| b["reason"] = json!("a".repeat(1001)))
        .await
        .assert_invalid(&["reason"]);
    send(&|b| b["operation"] = json!("employees.role.promote"))
        .await
        .assert_invalid(&["operation"]);
    send(&|b| b["operation"] = json!(""))
        .await
        .assert_invalid(&["operation"]);
    send(&|b| b["params"]["role"] = json!("admin"))
        .await
        .assert_invalid(&["params.role"]);
    send(&|b| b["params"]["extra"] = json!("x"))
        .await
        .assert_invalid(&["params.extra"]);
    // An operation that takes rights away is run directly, and is not asked for.
    let direct = send(&|b| {
        b["operation"] = json!("employees.role.remove");
        b["params"]["role"] = json!("hr_officer");
    })
    .await;
    direct.assert_invalid(&["operation"]);
    direct.assert_invalid_messages(&[("operation", "Operasi ini tidak butuh persetujuan; jalankan langsung.")]);

    assert_eq!(SupportOperationApproval::query().count().await?, 0);

    // A tenant that cannot be called is a message on the form as well.
    let mut closed = tenant_named("tutup").await?;
    laravel::model::update!(closed {
        status: TenantStatus::Suspended
    })
    .await?;
    app.post(asks_of(&closed))
        .acting_as(&world.requester)
        .with_session(proof())
        .json(body())
        .await
        .assert_invalid(&["operation"]);
    assert_eq!(SupportOperationApproval::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn a_risky_operation_sent_to_the_direct_route_shows_the_clear_refusal_and_writes_nothing(
    app: Application,
) -> laravel::Result<()> {
    let world = world().await?;
    let http = hrms_accepts();

    for (operation, params) in [
        (
            "employees.role.add",
            json!({ "employee_number": "E-001", "role": "hr_manager" }),
        ),
        (
            "employees.permission.grant",
            json!({ "employee_number": "E-001", "permission": "employees.view" }),
        ),
    ] {
        let mut sent = body();
        sent["operation"] = json!(operation);
        sent["params"] = params;
        let response = app
            .post(format!("/superadmin/tenants/{}/support-operations", world.tenant.slug))
            .acting_as(&world.requester)
            .with_session(proof())
            .json(sent)
            .await;

        response.assert_invalid_messages(&[(
            "operation",
            "Operasi ini butuh persetujuan orang kedua. Ajukan permintaan persetujuan lebih dulu; operasi baru berjalan setelah disetujui.",
        )]);
    }
    assert_eq!(SupportOperation::query().count().await?, 0);
    assert_eq!(SupportOperationApproval::query().count().await?, 0);
    http.assert_nothing_sent();

    Ok(())
}

#[laravel::test]
async fn a_request_is_made_pending_and_opens_on_its_own_page(app: Application) -> laravel::Result<()> {
    let world = world().await?;

    let response = app
        .post(asks_of(&world.tenant))
        .acting_as(&world.requester)
        .with_session(proof())
        .json(body())
        .await;

    let request = SupportOperationApproval::query().first_or_fail().await?;
    response.assert_redirect_to(one(&request));
    assert_eq!(request.status, ApprovalStatus::Pending);
    assert_eq!(request.tenant_id, world.tenant.id);
    assert_eq!(request.requester_id, world.requester.id);
    assert_eq!(request.ticket, "TKT-800");

    Ok(())
}

#[laravel::test]
async fn only_approvers_see_the_queue_and_never_their_own_requests(app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let theirs = ask(&app, &world).await?;
    // The approver asks for one as well, which is not in their queue but is in their own list.
    app.post(asks_of(&world.tenant))
        .acting_as(&world.approver)
        .with_session(proof())
        .json(body())
        .await
        .assert_redirect();
    let own = SupportOperationApproval::query()
        .filter(SupportOperationApproval::requester_id.eq(world.approver.id))
        .first_or_fail()
        .await?;

    app.get("/superadmin/support-operation-approvals")
        .acting_as(&world.approver)
        .await
        .assert_inertia()
        .component(PAGE)
        .equals("approver", true)
        .has_count("queue", 1)
        .equals("queue.0.id", theirs.id)
        .has_count("mine", 1)
        .equals("mine.0.id", own.id);

    // A plain operator sees their own and no queue, and is told why.
    app.get("/superadmin/support-operation-approvals")
        .acting_as(&world.requester)
        .await
        .assert_inertia()
        .component(PAGE)
        .equals("approver", false)
        .has_count("queue", 0)
        .has_count("mine", 1)
        .equals("mine.0.id", theirs.id);

    // Not the team's at all.
    let plain = person(None).await?;
    app.get("/superadmin/support-operation-approvals")
        .acting_as(&plain)
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn the_decision_must_carry_the_hash_that_was_shown(app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let request = ask(&app, &world).await?;
    let decide = |data: Value| {
        app.post(format!("{}/decision", one(&request)))
            .acting_as(&world.approver)
            .with_session(proof())
            .json(data)
    };

    decide(json!({ "decision": "approve" }))
        .await
        .assert_invalid(&["seen_hash"]);
    decide(json!({ "decision": "approve", "seen_hash": "" }))
        .await
        .assert_invalid(&["seen_hash"]);
    decide(json!({ "decision": "approve", "seen_hash": "0".repeat(64) }))
        .await
        .assert_invalid(&["seen_hash"]);
    decide(json!({ "decision": "maybe" }))
        .await
        .assert_invalid(&["decision"]);
    assert_eq!(status_of(&request).await?, ApprovalStatus::Pending);

    decide(json!({ "decision": "approve", "seen_hash": request.params_sha256 }))
        .await
        .assert_redirect_to(one(&request));
    assert_eq!(status_of(&request).await?, ApprovalStatus::Approved);
    let kept = SupportOperationApproval::find_or_fail(request.id).await?;
    assert_eq!(kept.approver_id, Some(world.approver.id));

    Ok(())
}

#[laravel::test]
async fn a_rejection_needs_a_reason(app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let request = ask(&app, &world).await?;
    let decide = |data: Value| {
        app.post(format!("{}/decision", one(&request)))
            .acting_as(&world.approver)
            .with_session(proof())
            .json(data)
    };

    decide(json!({ "decision": "reject" }))
        .await
        .assert_invalid(&["reason"]);
    decide(json!({ "decision": "reject", "reason": "   " }))
        .await
        .assert_invalid(&["reason"]);
    decide(json!({ "decision": "reject", "reason": "a".repeat(1001) }))
        .await
        .assert_invalid(&["reason"]);
    assert_eq!(status_of(&request).await?, ApprovalStatus::Pending);

    decide(json!({ "decision": "reject", "reason": "Bukan peran yang disebut di tiket" }))
        .await
        .assert_redirect_to(one(&request));
    let kept = SupportOperationApproval::find_or_fail(request.id).await?;
    assert_eq!(kept.status, ApprovalStatus::Rejected);
    assert_eq!(kept.decision_note.as_deref(), Some("Bukan peran yang disebut di tiket"));

    Ok(())
}

#[laravel::test]
async fn the_requester_cannot_decide_and_a_plain_operator_cannot_decide(app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let request = ask(&app, &world).await?;
    let colleague = person(Some(SupportRole::Operator)).await?;
    let admin = person(Some(SupportRole::Admin)).await?;
    // An admin who asked may not decide their own, though they may decide another's.
    app.post(asks_of(&world.tenant))
        .acting_as(&admin)
        .with_session(proof())
        .json(body())
        .await
        .assert_redirect();
    let admins = SupportOperationApproval::query()
        .filter(SupportOperationApproval::requester_id.eq(admin.id))
        .first_or_fail()
        .await?;

    for (who, target) in [(&world.requester, &request), (&colleague, &request), (&admin, &admins)] {
        for data in [
            json!({ "decision": "approve", "seen_hash": target.params_sha256 }),
            json!({ "decision": "reject", "reason": "Tidak sesuai tiket" }),
        ] {
            app.post(format!("{}/decision", one(target)))
                .acting_as(who)
                .with_session(proof())
                .json(data)
                .await
                .assert_status(403);
        }
    }

    assert_eq!(status_of(&request).await?, ApprovalStatus::Pending);
    assert_eq!(status_of(&admins).await?, ApprovalStatus::Pending);
    assert_eq!(audited("admin_support_operation_approval_approved").await?, 0);

    Ok(())
}

#[laravel::test]
async fn an_operator_cannot_read_another_operators_request(app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let request = ask(&app, &world).await?;
    let colleague = person(Some(SupportRole::Operator)).await?;
    let admin = person(Some(SupportRole::Admin)).await?;
    let plain = person(None).await?;

    for who in [&colleague, &plain] {
        app.get(one(&request)).acting_as(who).await.assert_not_found();
    }
    for who in [&world.requester, &world.approver, &admin] {
        app.get(one(&request)).acting_as(who).await.assert_ok();
    }

    Ok(())
}

#[laravel::test]
async fn reading_a_request_by_someone_who_did_not_ask_for_it_is_written_to_the_audit_trail(
    app: Application,
) -> laravel::Result<()> {
    let world = world().await?;
    let request = ask(&app, &world).await?;
    let admin = person(Some(SupportRole::Admin)).await?;
    let colleague = person(Some(SupportRole::Operator)).await?;
    let action = "admin_support_operation_approval_viewed";

    // The one who asked reads their own without a trace; a colleague who may not is told it is not there.
    app.get(one(&request)).acting_as(&world.requester).await.assert_ok();
    app.get(one(&request)).acting_as(&colleague).await.assert_not_found();
    assert_eq!(audited(action).await?, 0);

    app.get(one(&request)).acting_as(&world.approver).await.assert_ok();
    app.get(one(&request)).acting_as(&admin).await.assert_ok();
    // Reading again is another reading.
    app.get(one(&request)).acting_as(&world.approver).await.assert_ok();

    let seen = AuditEvent::query()
        .filter(AuditEvent::action.eq(action))
        .order_by(AuditEvent::id.asc())
        .get()
        .await?;
    let who: Vec<Option<u64>> = seen.iter().map(|event| event.user_id).collect();
    assert_eq!(who, [Some(world.approver.id), Some(admin.id), Some(world.approver.id)]);
    assert!(seen.iter().all(|event| event.tenant_id == Some(world.tenant.id)));
    let target = seen[0].target.clone().unwrap_or_default();
    assert!(target.contains(&request.operation), "{target}");
    let note = seen[0].reason.clone().unwrap_or_default();
    assert!(note.contains(&format!("#{}", request.id)), "{note}");

    Ok(())
}

#[laravel::test]
async fn what_the_page_offers_follows_who_is_looking_and_where_the_request_stands(
    app: Application,
) -> laravel::Result<()> {
    let world = world().await?;
    let request = ask(&app, &world).await?;

    let shown = |who: &User| app.get(one(&request)).acting_as(who);
    shown(&world.requester)
        .await
        .assert_inertia()
        .component(PAGE)
        .equals("can_decide", false)
        .equals("can_cancel", true)
        .equals("can_run", false)
        .equals("approval.status", "pending")
        .equals("approval.hash", request.params_sha256.as_str())
        .equals("approval.params.employee_number", "E-001")
        .equals("approval.params.role", "hr_manager");
    shown(&world.approver)
        .await
        .assert_inertia()
        .equals("can_decide", true)
        .equals("can_cancel", false)
        .equals("can_run", false);

    let agreed = agreed(&app, &world).await?;
    assert_eq!(agreed.status, ApprovalStatus::Approved);
    app.get(one(&agreed))
        .acting_as(&world.requester)
        .await
        .assert_inertia()
        .equals("can_decide", false)
        .equals("can_cancel", true)
        .equals("can_run", true)
        .equals("approval.status", "approved");
    app.get(one(&agreed))
        .acting_as(&world.approver)
        .await
        .assert_inertia()
        .equals("can_decide", false)
        .equals("can_run", false);

    Ok(())
}

#[laravel::test]
async fn only_the_requester_can_cancel_and_run(app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let request = agreed(&app, &world).await?;
    let http = hrms_accepts();
    let admin = person(Some(SupportRole::Admin)).await?;

    for who in [&world.approver, &admin] {
        app.delete(one(&request))
            .acting_as(who)
            .with_session(proof())
            .await
            .assert_not_found();
        app.post(format!("{}/run", one(&request)))
            .acting_as(who)
            .with_session(proof())
            .json(json!({ "reason": "Saya yang menjalankan" }))
            .await
            .assert_not_found();
    }
    assert_eq!(status_of(&request).await?, ApprovalStatus::Approved);
    http.assert_nothing_sent();

    app.delete(one(&request))
        .acting_as(&world.requester)
        .with_session(proof())
        .await
        .assert_redirect();
    assert_eq!(status_of(&request).await?, ApprovalStatus::Cancelled);
    assert_eq!(audited("admin_support_operation_approval_cancelled").await?, 1);
    // A request that was taken back is not run.
    app.post(format!("{}/run", one(&request)))
        .acting_as(&world.requester)
        .with_session(proof())
        .json(json!({}))
        .await
        .assert_invalid(&["run"]);
    http.assert_nothing_sent();

    Ok(())
}

#[laravel::test]
async fn running_an_approved_request_redirects_to_it_with_the_outcome(app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let request = agreed(&app, &world).await?;
    let http = hrms_accepts();

    let response = app
        .post(format!("{}/run", one(&request)))
        .acting_as(&world.requester)
        .with_session(proof())
        .json(json!({ "reason": "Parameter sudah saya periksa lagi" }))
        .await;

    response.assert_redirect_to(one(&request));
    response.assert_session_where::<String>("status", |status| status.starts_with("Operasi dijalankan."));
    http.assert_sent_count(1);
    let kept = SupportOperationApproval::find_or_fail(request.id).await?;
    assert_eq!(kept.status, ApprovalStatus::Used);
    let run = SupportOperation::query().first_or_fail().await?;
    assert_eq!(run.status, OperationStatus::Succeeded);
    assert_eq!(run.approval_id, Some(request.id));
    assert_eq!(run.approver_id, Some(world.approver.id));
    assert_eq!(run.operator_id, world.requester.id);
    assert_eq!(audited("admin_support_operation_run").await?, 1);

    // The page now says how it went.
    app.get(one(&request))
        .acting_as(&world.requester)
        .await
        .assert_inertia()
        .equals("approval.status", "used")
        .equals("approval.run.status", "succeeded")
        .equals("can_run", false)
        .equals("can_cancel", false);

    Ok(())
}

#[laravel::test]
async fn a_second_run_click_is_refused_with_a_clear_message(app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let request = agreed(&app, &world).await?;
    let http = hrms_accepts();
    let run = |app: &Application| {
        app.post(format!("{}/run", one(&request)))
            .acting_as(&world.requester)
            .with_session(proof())
            .json(json!({}))
    };

    run(&app).await.assert_redirect();
    let again = run(&app).await;

    again.assert_invalid(&["run"]);
    again.assert_invalid_messages(&[("run", "Persetujuan ini sudah dipakai untuk satu operasi.")]);
    http.assert_sent_count(1);
    assert_eq!(SupportOperation::query().count().await?, 1);

    Ok(())
}

#[laravel::test]
async fn a_request_not_yet_approved_is_not_run(app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let request = ask(&app, &world).await?;
    let http = hrms_accepts();

    let response = app
        .post(format!("{}/run", one(&request)))
        .acting_as(&world.requester)
        .with_session(proof())
        .json(json!({}))
        .await;

    response.assert_invalid(&["run"]);
    http.assert_nothing_sent();
    assert_eq!(status_of(&request).await?, ApprovalStatus::Pending);

    Ok(())
}

#[laravel::test]
async fn history_never_shows_another_tenants_requests(app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let theirs = tenant_named("sentosa").await?;
    ask(&app, &world).await?;
    app.post(asks_of(&theirs))
        .acting_as(&world.requester)
        .with_session(proof())
        .json(body())
        .await
        .assert_redirect();
    let both = User::factory()
        .with_two_factor(SECRET)
        .superadmin()
        .support(SupportRole::Operator)
        .create()
        .await?;
    let both = User::find_or_fail(both.id).await?;
    let plain = User::factory().with_two_factor(SECRET).superadmin().create().await?;
    let plain = User::find_or_fail(plain.id).await?;

    app.get("/superadmin/tenants/maju-jaya")
        .acting_as(&both)
        .await
        .assert_inertia()
        .component("superadmin/Tenant")
        .has_count("operationApprovals", 1)
        .equals("operationApprovals.0.ticket", "TKT-800");
    app.get("/superadmin/tenants/sentosa")
        .acting_as(&both)
        .await
        .assert_inertia()
        .has_count("operationApprovals", 1);
    app.get("/superadmin/tenants/maju-jaya")
        .acting_as(&plain)
        .await
        .assert_inertia()
        .has_count("operationApprovals", 0);

    Ok(())
}

#[laravel::test]
async fn a_revoked_role_can_no_longer_request_approve_or_run(app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let waiting = ask(&app, &world).await?;
    let agreed = agreed(&app, &world).await?;
    let http = hrms_accepts();

    app.command(&format!("support:revoke {}", world.requester.email))
        .await
        .assert_successful();
    app.command(&format!("support:revoke {}", world.approver.email))
        .await
        .assert_successful();

    // Asked by a session that still has the old person in hand, each action looks again.
    app.post(asks_of(&world.tenant))
        .acting_as(&world.requester)
        .with_session(proof())
        .json(body())
        .await
        .assert_status(403);
    app.post(format!("{}/decision", one(&waiting)))
        .acting_as(&world.approver)
        .with_session(proof())
        .json(json!({ "decision": "approve", "seen_hash": waiting.params_sha256 }))
        .await
        .assert_status(403);
    app.post(format!("{}/run", one(&agreed)))
        .acting_as(&world.requester)
        .with_session(proof())
        .json(json!({}))
        .await
        .assert_status(403);
    // And by the person as the database has them now, the pages are not there.
    let now = User::find_or_fail(world.requester.id).await?;
    app.post(format!("{}/run", one(&agreed)))
        .acting_as(&now)
        .with_session(proof())
        .json(json!({}))
        .await
        .assert_not_found();

    assert_eq!(status_of(&waiting).await?, ApprovalStatus::Pending);
    assert_eq!(status_of(&agreed).await?, ApprovalStatus::Approved);
    assert_eq!(SupportOperation::query().count().await?, 0);
    http.assert_nothing_sent();

    Ok(())
}

#[laravel::test]
async fn no_token_params_secret_or_credential_is_in_any_prop_beyond_the_exact_params(
    app: Application,
) -> laravel::Result<()> {
    let world = world().await?;
    let request = agreed(&app, &world).await?;
    let _http = hrms_accepts();
    app.post(format!("{}/run", one(&request)))
        .acting_as(&world.requester)
        .with_session(proof())
        .json(json!({}))
        .await
        .assert_redirect();
    let run = SupportOperation::query().first_or_fail().await?;
    let both = User::factory()
        .with_two_factor(SECRET)
        .superadmin()
        .support(SupportRole::Operator)
        .create()
        .await?;
    let both = User::find_or_fail(both.id).await?;

    let pages = [
        app.get(one(&request)).acting_as(&world.requester).await.text(),
        app.get(one(&request)).acting_as(&world.approver).await.text(),
        app.get("/superadmin/support-operation-approvals")
            .acting_as(&world.requester)
            .await
            .text(),
        app.get("/superadmin/support-operation-approvals")
            .acting_as(&world.approver)
            .await
            .text(),
        app.get("/superadmin/tenants/maju-jaya").acting_as(&both).await.text(),
    ];

    for text in pages {
        assert!(!text.contains("eyJ"), "a token is in the page");
        assert!(!text.contains(&run.jti), "the name of the token is in the page");
        for word in ["secret_hash", "client_secret", "Bearer ", "password"] {
            assert!(!text.contains(word), "{word}");
        }
    }
    // The lists say what was asked and never its values; only the request itself shows them (and the
    // history of runs, which always did).
    let listed = app
        .get("/superadmin/support-operation-approvals")
        .acting_as(&world.requester)
        .await
        .text();
    assert!(!listed.contains("E-001") && !listed.contains("hr_manager"), "{listed}");

    Ok(())
}

#[laravel::test]
async fn every_write_leaves_an_audit_event(app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let _http = hrms_accepts();
    let rejected = ask(&app, &world).await?;
    let cancelled = ask(&app, &world).await?;
    let run = agreed(&app, &world).await?;

    app.post(format!("{}/decision", one(&rejected)))
        .acting_as(&world.approver)
        .with_session(proof())
        .json(json!({ "decision": "reject", "reason": "Tidak sesuai tiket" }))
        .await
        .assert_redirect();
    app.delete(one(&cancelled))
        .acting_as(&world.requester)
        .with_session(proof())
        .await
        .assert_redirect();
    app.post(format!("{}/run", one(&run)))
        .acting_as(&world.requester)
        .with_session(proof())
        .json(json!({}))
        .await
        .assert_redirect();

    for (action, times) in [
        ("admin_support_operation_approval_requested", 3),
        ("admin_support_operation_approval_approved", 1),
        ("admin_support_operation_approval_rejected", 1),
        ("admin_support_operation_approval_cancelled", 1),
        ("admin_support_operation_run", 1),
    ] {
        assert_eq!(audited(action).await?, times, "{action}");
    }
    let event = AuditEvent::query()
        .filter(AuditEvent::action.eq("admin_support_operation_approval_approved"))
        .first_or_fail()
        .await?;
    assert_eq!(event.user_id, Some(world.approver.id));
    assert_eq!(event.tenant_id, Some(world.tenant.id));
    let run_event = AuditEvent::query()
        .filter(AuditEvent::action.eq("admin_support_operation_run"))
        .first_or_fail()
        .await?;
    assert!(
        run_event
            .target
            .as_deref()
            .is_some_and(|target| target.contains("employees.role.add")),
        "{:?}",
        run_event.target
    );
    assert!(
        run_event
            .reason
            .as_deref()
            .is_some_and(|reason| reason.contains(&format!("#{}", run.id))),
        "the event names the agreement: {:?}",
        run_event.reason
    );

    Ok(())
}

// --- added by the mutation test of S3b: each of these fails against one removed check --------------------

#[laravel::test]
async fn a_requester_who_may_also_decide_is_not_offered_the_decision_on_their_own_request(
    app: Application,
) -> laravel::Result<()> {
    let world = world().await?;
    let admin = person(Some(SupportRole::Admin)).await?;
    app.post(asks_of(&world.tenant))
        .acting_as(&admin)
        .with_session(proof())
        .json(body())
        .await
        .assert_redirect();
    let own = SupportOperationApproval::query()
        .filter(SupportOperationApproval::requester_id.eq(admin.id))
        .first_or_fail()
        .await?;

    app.get(one(&own))
        .acting_as(&admin)
        .await
        .assert_inertia()
        .component(PAGE)
        .equals("can_decide", false)
        .equals("can_cancel", true);
    // The same request is offered to someone else who may decide, so that the answer above says something.
    app.get(one(&own))
        .acting_as(&world.approver)
        .await
        .assert_inertia()
        .equals("can_decide", true)
        .equals("can_cancel", false);

    Ok(())
}

#[laravel::test]
async fn the_lists_never_carry_the_params_and_the_request_itself_does_for_who_may_see_it(
    app: Application,
) -> laravel::Result<()> {
    let world = world().await?;
    let request = ask(&app, &world).await?;

    let queue = app
        .get("/superadmin/support-operation-approvals")
        .acting_as(&world.approver)
        .await;
    queue
        .assert_inertia()
        .component(PAGE)
        .has_count("queue", 1)
        .equals("queue.0.id", request.id);
    let text = queue.text();
    assert!(
        !text.contains("E-001") && !text.contains("hr_manager"),
        "the queue shows values: {text}"
    );
    assert!(!text.contains(&request.params_sha256), "the queue shows the hash");

    let mine = app
        .get("/superadmin/support-operation-approvals")
        .acting_as(&world.requester)
        .await
        .text();
    assert!(
        !mine.contains("E-001") && !mine.contains("hr_manager"),
        "the own list shows values: {mine}"
    );

    for who in [&world.approver, &world.requester] {
        app.get(one(&request))
            .acting_as(who)
            .await
            .assert_inertia()
            .equals("approval.params.employee_number", "E-001")
            .equals("approval.params.role", "hr_manager")
            .equals("approval.hash", request.params_sha256.as_str());
    }

    Ok(())
}

#[laravel::test]
async fn an_approval_without_the_hash_is_told_it_did_not_arrive(app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let request = ask(&app, &world).await?;

    for data in [
        json!({ "decision": "approve" }),
        json!({ "decision": "approve", "seen_hash": "" }),
    ] {
        app.post(format!("{}/decision", one(&request)))
            .acting_as(&world.approver)
            .with_session(proof())
            .json(data)
            .await
            .assert_invalid_messages(&[(
                "seen_hash",
                "Parameter yang Anda lihat tidak ikut terkirim. Muat ulang halaman.",
            )]);
    }
    assert_eq!(status_of(&request).await?, ApprovalStatus::Pending);

    // A hash that did arrive and is wrong is a different thing, and says so.
    app.post(format!("{}/decision", one(&request)))
        .acting_as(&world.approver)
        .with_session(proof())
        .json(json!({ "decision": "approve", "seen_hash": "0".repeat(64) }))
        .await
        .assert_invalid_messages(&[(
            "seen_hash",
            "Parameter permintaan berbeda dari yang Anda lihat. Buka permintaan ini lagi dan periksa yang terbaru.",
        )]);

    Ok(())
}
