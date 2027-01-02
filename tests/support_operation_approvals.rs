//! A second person's agreement to a named operation: who may ask for it, who may give it and on what
//! terms, how long it lasts, and that it is given once. And, from the request that was agreed to, the
//! order that is signed and the call that follows: once, for the requester, as it was asked.

use app::actions::oauth;
use app::models::{
    ApplicationStatus, ApprovalStatus, AuditEvent, OperationRisk, OperationStatus, SupportOperation,
    SupportOperationApproval, SupportRole, Tenant, TenantApplication, TenantStatus, User,
};
use app::tenancy::support::operation_approvals::{
    self, ApprovalRefusal, LIFETIME_HOURS, approve, cancel, carry_out, expire_due, for_tenant, reject, waiting_for,
};
use app::tenancy::support::operation_catalog::params_sha256;
use app::tenancy::support::operation_token::{Approval, OperationRequest, Refusal, issue_with};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use laravel::db::Json;
use laravel::http::client::{self, HttpFake, Request};
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};

const SECRET: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
const EVENTS: &str = "http://localhost:4001/api/sso-sas/events";

async fn member(role: SupportRole) -> laravel::Result<User> {
    let user = User::factory().with_two_factor(SECRET).support(role).create().await?;

    User::find_or_fail(user.id).await
}

async fn hrms_client() -> laravel::Result<()> {
    let (client, _) =
        oauth::register_client("HRMS", &["http://localhost:4001/callback".to_owned()], None, true).await?;
    let client = oauth::link_to_application(client, "hrms", None).await?;
    oauth::set_notification_uris(client, None, Some(EVENTS)).await?;

    Ok(())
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

struct World {
    tenant: Tenant,
    requester: User,
    approver: User,
}

async fn world() -> laravel::Result<World> {
    hrms_client().await?;

    Ok(World {
        tenant: tenant_named("maju-jaya").await?,
        requester: member(SupportRole::Operator).await?,
        approver: member(SupportRole::Approver).await?,
    })
}

fn add_role_params() -> Value {
    json!({ "employee_number": "E-001", "role": "hr_manager" })
}

fn request_of(operation: &str, params: Value) -> OperationRequest {
    OperationRequest {
        operation: operation.to_owned(),
        ticket: "TKT-700".to_owned(),
        reason: "Karyawan dipindahkan ke divisi SDM dan butuh peran baru".to_owned(),
        params,
    }
}

fn add_role() -> OperationRequest {
    request_of("employees.role.add", add_role_params())
}

async fn asked(world: &World) -> laravel::Result<SupportOperationApproval> {
    Ok(
        operation_approvals::request(&world.requester, &world.tenant, &add_role())
            .await?
            .expect("requested"),
    )
}

async fn rows() -> laravel::Result<u64> {
    SupportOperationApproval::query().count().await
}

async fn stored(request: &SupportOperationApproval) -> laravel::Result<SupportOperationApproval> {
    SupportOperationApproval::find_or_fail(request.id).await
}

async fn audit_count(action: &str) -> laravel::Result<u64> {
    AuditEvent::query().filter(AuditEvent::action.eq(action)).count().await
}

#[laravel::test]
async fn a_request_is_pending_and_carries_the_params_hash_it_was_made_with(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let world = world().await?;

    let request = asked(&world).await?;

    assert_eq!(request.status, ApprovalStatus::Pending);
    assert_eq!(request.tenant_id, world.tenant.id);
    assert_eq!(request.requester_id, world.requester.id);
    assert_eq!(request.operation, "employees.role.add");
    assert_eq!(request.params.0, add_role_params());
    assert_eq!(request.params_sha256, params_sha256(&add_role_params()));
    assert_eq!(request.risk, OperationRisk::High);
    assert_eq!(request.ticket, "TKT-700");
    assert_eq!(request.approver_id, None);
    assert_eq!((request.decided_at, request.used_at), (None, None));
    assert_eq!(LIFETIME_HOURS, 4);
    assert_eq!(
        request.expires_at.as_second(),
        laravel::now().timestamp().as_second() + 4 * 3600
    );
    assert_eq!(stored(&request).await?.params_sha256, request.params_sha256);

    Ok(())
}

#[laravel::test]
async fn only_operations_that_need_approval_can_be_requested(_app: Application) -> laravel::Result<()> {
    let world = world().await?;

    for direct in [
        request_of(
            "employees.role.remove",
            json!({ "employee_number": "E-001", "role": "hr_officer" }),
        ),
        request_of(
            "employees.permission.revoke",
            json!({ "employee_number": "E-001", "permission": "employees.view" }),
        ),
        request_of("employees.access.revoke", json!({ "employee_number": "E-001" })),
    ] {
        assert!(
            operation_approvals::request(&world.requester, &world.tenant, &direct)
                .await
                .is_err(),
            "{} asked for an agreement it does not need",
            direct.operation
        );
    }
    assert_eq!(rows().await?, 0);

    let grant = request_of(
        "employees.permission.grant",
        json!({ "employee_number": "E-001", "permission": "employees.view" }),
    );
    assert!(
        operation_approvals::request(&world.requester, &world.tenant, &grant)
            .await?
            .is_ok()
    );
    assert_eq!(rows().await?, 1);

    Ok(())
}

#[laravel::test]
async fn a_request_is_validated_like_an_order_before_anything_is_written(_app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let with = |change: &dyn Fn(&mut OperationRequest)| {
        let mut request = add_role();
        change(&mut request);

        request
    };

    for (label, bad) in [
        ("no ticket", with(&|request| request.ticket = "  ".to_owned())),
        ("a long ticket", with(&|request| request.ticket = "T".repeat(121))),
        (
            "a short reason",
            with(&|request| request.reason = "terlalu pendek".to_owned()),
        ),
        ("a long reason", with(&|request| request.reason = "a".repeat(1001))),
        (
            "an unknown operation",
            with(&|request| request.operation = "employees.role.promote".to_owned()),
        ),
        (
            "an extra parameter",
            with(&|request| request.params["admin"] = json!("true")),
        ),
        (
            "a missing parameter",
            with(&|request| request.params = json!({ "role": "hr_manager" })),
        ),
        (
            "a role nobody has",
            with(&|request| request.params["role"] = json!("owner")),
        ),
        (
            "a parameter that is no text",
            with(&|request| request.params["role"] = json!(7)),
        ),
        (
            "params that are no object",
            with(&|request| request.params = json!(["E-001"])),
        ),
    ] {
        let outcome = operation_approvals::request(&world.requester, &world.tenant, &bad).await;

        assert!(outcome.is_err(), "{label} was taken");
    }

    // Not a person of the support team, or one who lost the second step or the account.
    let nobody = User::factory().with_two_factor(SECRET).create().await?;
    let no_second_step = User::factory().support(SupportRole::Operator).create().await?;
    let suspended = member(SupportRole::Operator).await?;
    update!(User::query().filter(User::id.eq(suspended.id)) { suspended_at: laravel::now() }).await?;
    for person in [&nobody, &no_second_step, &suspended] {
        assert!(
            operation_approvals::request(person, &world.tenant, &add_role())
                .await
                .is_err()
        );
    }
    // Whose role was taken away after they opened the page.
    let revoked = member(SupportRole::Operator).await?;
    let mut still_in_hand = revoked.clone();
    update!(still_in_hand {
        support_role: None::<SupportRole>
    })
    .await?;
    assert!(
        operation_approvals::request(&revoked, &world.tenant, &add_role())
            .await
            .is_err()
    );
    assert_eq!(rows().await?, 0);

    // A tenant that cannot be reached is a refusal the person can act on.
    let mut suspended_tenant = tenant_named("tutup").await?;
    update!(suspended_tenant {
        status: TenantStatus::Suspended
    })
    .await?;
    let mut unready = tenant_named("belum-siap").await?;
    update!(unready {
        database_name: None::<String>
    })
    .await?;
    let no_hrms = create!(Tenant {
        name: "PT Tanpa HRMS",
        slug: "tanpa-hrms",
        status: TenantStatus::Active,
        database_name: Some("db_tanpa_hrms"),
    })
    .await?;
    for tenant in [
        &Tenant::find_or_fail(suspended_tenant.id).await?,
        &Tenant::find_or_fail(unready.id).await?,
        &no_hrms,
    ] {
        let outcome = operation_approvals::request(&world.requester, tenant, &add_role()).await?;

        assert_eq!(outcome.err(), Some(ApprovalRefusal::TenantNotReady), "{}", tenant.slug);
    }
    assert_eq!(rows().await?, 0);

    Ok(())
}

#[laravel::test]
async fn a_request_with_no_hrms_client_to_call_is_refused_and_writes_nothing(_app: Application) -> laravel::Result<()> {
    let requester = member(SupportRole::Operator).await?;
    let tenant = tenant_named("maju-jaya").await?;

    let outcome = operation_approvals::request(&requester, &tenant, &add_role()).await?;

    assert_eq!(
        outcome.err(),
        Some(ApprovalRefusal::Order(Refusal::NoApplicationAddress))
    );
    assert_eq!(rows().await?, 0);

    Ok(())
}

#[laravel::test]
async fn the_requester_cannot_approve_their_own_request(_app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let admin = member(SupportRole::Admin).await?;
    let request = operation_approvals::request(&admin, &world.tenant, &add_role())
        .await?
        .expect("requested");

    let outcome = approve(request.id, &admin, &request.params_sha256).await?;

    assert_eq!(outcome.err(), Some(ApprovalRefusal::SameAsRequester));
    assert_eq!(stored(&request).await?.status, ApprovalStatus::Pending);
    let outcome = reject(request.id, &admin, "Saya tidak jadi meminta").await?;
    assert_eq!(outcome.err(), Some(ApprovalRefusal::SameAsRequester));
    assert_eq!(stored(&request).await?.status, ApprovalStatus::Pending);

    Ok(())
}

#[laravel::test]
async fn an_operator_who_is_not_an_approver_cannot_approve(_app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let request = asked(&world).await?;
    let colleague = member(SupportRole::Operator).await?;
    let nobody = User::factory().with_two_factor(SECRET).create().await?;

    for person in [&colleague, &nobody] {
        let outcome = approve(request.id, person, &request.params_sha256).await?;
        assert_eq!(outcome.err(), Some(ApprovalRefusal::NotAnApprover));
        let outcome = reject(request.id, person, "Tidak berhak").await?;
        assert_eq!(outcome.err(), Some(ApprovalRefusal::NotAnApprover));
    }
    assert_eq!(stored(&request).await?.status, ApprovalStatus::Pending);

    // An admin may, like an approver.
    let admin = member(SupportRole::Admin).await?;
    assert!(approve(request.id, &admin, &request.params_sha256).await?.is_ok());

    Ok(())
}

#[laravel::test]
async fn an_approver_whose_role_was_revoked_or_who_lost_two_factor_cannot_approve(
    _app: Application,
) -> laravel::Result<()> {
    let world = world().await?;
    let request = asked(&world).await?;

    // The page was open with the person in hand; the database says otherwise by the time they click.
    let mut revoked = member(SupportRole::Approver).await?;
    let holding = revoked.clone();
    update!(revoked {
        support_role: None::<SupportRole>
    })
    .await?;
    let mut without_second_step = member(SupportRole::Approver).await?;
    update!(without_second_step {
        two_factor_confirmed_at: None::<Timestamp>
    })
    .await?;
    let mut suspended = member(SupportRole::Admin).await?;
    update!(suspended {
        suspended_at: laravel::now()
    })
    .await?;
    let mut demoted = member(SupportRole::Admin).await?;
    update!(demoted {
        support_role: SupportRole::Operator
    })
    .await?;

    for person in [&holding, &without_second_step, &suspended, &demoted] {
        let outcome = approve(request.id, person, &request.params_sha256).await?;

        assert_eq!(outcome.err(), Some(ApprovalRefusal::NotAnApprover));
    }
    assert_eq!(stored(&request).await?.status, ApprovalStatus::Pending);
    assert_eq!(audit_count("admin_support_operation_approval_approved").await?, 0);

    Ok(())
}

#[laravel::test]
async fn approval_binds_to_the_hash_the_approver_saw(_app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let request = asked(&world).await?;
    let other = params_sha256(&json!({ "employee_number": "E-002", "role": "hr_manager" }));

    for seen in [other.as_str(), "", "  ", &request.params_sha256.to_uppercase(), "abc"] {
        let outcome = approve(request.id, &world.approver, seen).await?;

        assert_eq!(outcome.err(), Some(ApprovalRefusal::HashChanged), "seen {seen:?}");
        assert_eq!(stored(&request).await?.status, ApprovalStatus::Pending);
    }

    let approved = approve(request.id, &world.approver, &request.params_sha256)
        .await?
        .expect("approved");
    assert_eq!(approved.status, ApprovalStatus::Approved);
    assert_eq!(approved.approver_id, Some(world.approver.id));
    assert!(approved.decided_at.is_some());
    let kept = stored(&request).await?;
    assert_eq!(kept.status, ApprovalStatus::Approved);
    assert_eq!(kept.approver_id, Some(world.approver.id));

    Ok(())
}

#[laravel::test]
async fn the_hash_is_recomputed_from_the_stored_params(_app: Application) -> laravel::Result<()> {
    let world = world().await?;
    // A row whose hash is not that of its own parameters, as only a hand at the table could make one.
    let forged = create!(SupportOperationApproval {
        tenant_id: world.tenant.id,
        requester_id: world.requester.id,
        operation: "employees.role.add",
        params: Json(json!({ "employee_number": "E-999", "role": "hr_manager" })),
        params_sha256: params_sha256(&add_role_params()),
        ticket: "TKT-700",
        reason: "Karyawan dipindahkan ke divisi SDM dan butuh peran baru",
        risk: OperationRisk::High,
        status: ApprovalStatus::Pending,
        expires_at: laravel::now().plus(4.hours()).timestamp(),
    })
    .await?;

    // The approver saw the hash the row carries, and it is the one they send.
    let outcome = approve(forged.id, &world.approver, &forged.params_sha256).await?;

    assert_eq!(outcome.err(), Some(ApprovalRefusal::HashChanged));
    assert_eq!(stored(&forged).await?.status, ApprovalStatus::Pending);

    Ok(())
}

#[laravel::test]
async fn two_approvals_at_once_decide_exactly_once(_app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let request = asked(&world).await?;
    let second = member(SupportRole::Admin).await?;

    let (a, b) = tokio::join!(
        approve(request.id, &world.approver, &request.params_sha256),
        approve(request.id, &second, &request.params_sha256)
    );
    let (a, b) = (a?, b?);

    assert!(a.is_ok() ^ b.is_ok(), "exactly one approval wins");
    let loser = if a.is_ok() { b } else { a };
    assert_eq!(loser.err(), Some(ApprovalRefusal::AlreadyDecided));
    let winner = if stored(&request).await?.approver_id == Some(world.approver.id) {
        world.approver.id
    } else {
        second.id
    };
    assert_eq!(stored(&request).await?.approver_id, Some(winner));
    assert_eq!(audit_count("support_operation_approval_expired").await?, 0);

    Ok(())
}

#[laravel::test]
async fn an_approval_after_the_four_hours_is_refused_and_marks_it_expired(app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let request = asked(&world).await?;

    // The last second it can still be agreed to.
    app.travel_to(request.expires_at.minus(1.second()));
    let early = asked(&world).await?;
    assert!(approve(early.id, &world.approver, &early.params_sha256).await?.is_ok());

    app.travel_to(request.expires_at);
    let outcome = approve(request.id, &world.approver, &request.params_sha256).await?;

    assert_eq!(outcome.err(), Some(ApprovalRefusal::Expired));
    assert_eq!(stored(&request).await?.status, ApprovalStatus::Expired);
    // And it stays expired: a later answer does not revive it.
    let again = approve(request.id, &world.approver, &request.params_sha256).await?;
    assert_eq!(again.err(), Some(ApprovalRefusal::Expired));
    let rejected = reject(request.id, &world.approver, "Sudah lewat").await?;
    assert_eq!(rejected.err(), Some(ApprovalRefusal::Expired));

    Ok(())
}

#[laravel::test]
async fn a_rejection_needs_a_reason_and_is_final(_app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let request = asked(&world).await?;

    for reason in ["", "   ", &"a".repeat(1001)] {
        assert!(
            reject(request.id, &world.approver, reason).await.is_err(),
            "a rejection for {reason:?}"
        );
    }
    assert_eq!(stored(&request).await?.status, ApprovalStatus::Pending);

    let rejected = reject(request.id, &world.approver, "  Bukan peran yang disebut di tiket  ")
        .await?
        .expect("rejected");
    assert_eq!(rejected.status, ApprovalStatus::Rejected);
    assert_eq!(
        rejected.decision_note.as_deref(),
        Some("Bukan peran yang disebut di tiket")
    );
    assert_eq!(rejected.approver_id, Some(world.approver.id));
    let again = approve(request.id, &world.approver, &request.params_sha256).await?;
    assert_eq!(again.err(), Some(ApprovalRefusal::AlreadyDecided));
    assert_eq!(stored(&request).await?.status, ApprovalStatus::Rejected);

    Ok(())
}

#[laravel::test]
async fn a_decided_request_cannot_be_decided_again(_app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let request = asked(&world).await?;
    let second = member(SupportRole::Approver).await?;
    assert!(
        approve(request.id, &world.approver, &request.params_sha256)
            .await?
            .is_ok()
    );

    let again = approve(request.id, &second, &request.params_sha256).await?;
    assert_eq!(again.err(), Some(ApprovalRefusal::AlreadyDecided));
    let rejected = reject(request.id, &second, "Berubah pikiran").await?;
    assert_eq!(rejected.err(), Some(ApprovalRefusal::AlreadyDecided));
    assert_eq!(stored(&request).await?.approver_id, Some(world.approver.id));

    // A request that was taken back is over as well.
    let withdrawn = asked(&world).await?;
    assert!(cancel(withdrawn.id, &world.requester).await?);
    let outcome = approve(withdrawn.id, &world.approver, &withdrawn.params_sha256).await?;
    assert_eq!(outcome.err(), Some(ApprovalRefusal::AlreadyDecided));

    Ok(())
}

#[laravel::test]
async fn only_the_requester_can_cancel_and_only_before_it_is_used(_app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let request = asked(&world).await?;

    assert!(!cancel(request.id, &world.approver).await?, "not the requester");
    assert!(
        !cancel(request.id, &member(SupportRole::Admin).await?).await?,
        "not even an admin"
    );
    assert!(!cancel(request.id + 9_999, &world.requester).await?, "no such request");
    assert_eq!(stored(&request).await?.status, ApprovalStatus::Pending);
    assert!(cancel(request.id, &world.requester).await?);
    assert!(!cancel(request.id, &world.requester).await?, "once");
    assert_eq!(stored(&request).await?.status, ApprovalStatus::Cancelled);
    assert_eq!(
        audit_count("admin_support_operation_approval_cancelled").await?,
        0,
        "the handler writes that"
    );

    // Agreed to and not used yet can still be taken back.
    let agreed = asked(&world).await?;
    assert!(
        approve(agreed.id, &world.approver, &agreed.params_sha256)
            .await?
            .is_ok()
    );
    assert!(cancel(agreed.id, &world.requester).await?);
    assert_eq!(stored(&agreed).await?.status, ApprovalStatus::Cancelled);

    // Used, rejected and expired ones cannot.
    let mut used = asked(&world).await?;
    let mut approved = approve(used.id, &world.approver, &used.params_sha256)
        .await?
        .expect("approved");
    approved.used_at = Some(laravel::now().timestamp());
    assert!(approved.advance(ApprovalStatus::Approved, ApprovalStatus::Used).await?);
    used.status = ApprovalStatus::Used;
    assert!(!cancel(used.id, &world.requester).await?);
    assert_eq!(stored(&used).await?.status, ApprovalStatus::Used);
    let rejected = asked(&world).await?;
    reject(rejected.id, &world.approver, "Tidak sesuai tiket")
        .await?
        .expect("rejected");
    assert!(!cancel(rejected.id, &world.requester).await?);

    Ok(())
}

#[laravel::test]
async fn expire_due_expires_pending_and_approved_ones_and_leaves_the_rest(app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let pending = asked(&world).await?;
    let approved = asked(&world).await?;
    approve(approved.id, &world.approver, &approved.params_sha256)
        .await?
        .expect("approved");
    let rejected = asked(&world).await?;
    reject(rejected.id, &world.approver, "Tidak sesuai tiket")
        .await?
        .expect("rejected");
    let cancelled = asked(&world).await?;
    assert!(cancel(cancelled.id, &world.requester).await?);
    let mut used = asked(&world).await?;
    let mut agreed = approve(used.id, &world.approver, &used.params_sha256)
        .await?
        .expect("approved");
    agreed.used_at = Some(laravel::now().timestamp());
    assert!(agreed.advance(ApprovalStatus::Approved, ApprovalStatus::Used).await?);
    used.status = ApprovalStatus::Used;

    assert_eq!(expire_due().await?, 0, "nothing is due yet");
    // The last of them to be made is the last to run out.
    app.travel_to(used.expires_at);
    let fresh = asked(&world).await?;

    assert_eq!(expire_due().await?, 2);
    assert_eq!(stored(&pending).await?.status, ApprovalStatus::Expired);
    assert_eq!(stored(&approved).await?.status, ApprovalStatus::Expired);
    assert_eq!(stored(&rejected).await?.status, ApprovalStatus::Rejected);
    assert_eq!(stored(&cancelled).await?.status, ApprovalStatus::Cancelled);
    assert_eq!(stored(&used).await?.status, ApprovalStatus::Used);
    assert_eq!(stored(&fresh).await?.status, ApprovalStatus::Pending);
    assert_eq!(audit_count("support_operation_approval_expired").await?, 2);
    assert_eq!(expire_due().await?, 0, "nothing is expired twice");

    Ok(())
}

#[laravel::test]
async fn another_tenants_approval_is_not_listed_for_this_tenant(_app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let other_tenant = tenant_named("maju-lain").await?;
    let mine = asked(&world).await?;
    let theirs = operation_approvals::request(&world.requester, &other_tenant, &add_role())
        .await?
        .expect("requested");

    let listed: Vec<u64> = for_tenant(&world.tenant).await?.iter().map(|row| row.id).collect();
    let other_listed: Vec<u64> = for_tenant(&other_tenant).await?.iter().map(|row| row.id).collect();

    assert_eq!(listed, [mine.id]);
    assert_eq!(other_listed, [theirs.id]);

    // Newest first, and no more than the twenty the page shows.
    for _ in 0..21 {
        asked(&world).await?;
    }
    let listed = for_tenant(&world.tenant).await?;
    assert_eq!(listed.len(), 20);
    assert!(listed.windows(2).all(|pair| pair[0].id > pair[1].id));
    assert!(listed.iter().all(|row| row.tenant_id == world.tenant.id));

    Ok(())
}

#[laravel::test]
async fn the_queue_of_an_approver_holds_what_waits_for_them_oldest_first(app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let first = asked(&world).await?;
    let second = asked(&world).await?;
    let own = operation_approvals::request(&world.approver, &world.tenant, &add_role())
        .await?
        .expect("requested");
    let decided = asked(&world).await?;
    reject(decided.id, &world.approver, "Tidak sesuai tiket")
        .await?
        .expect("rejected");

    let waiting: Vec<u64> = waiting_for(&world.approver).await?.iter().map(|row| row.id).collect();
    assert_eq!(waiting, [first.id, second.id], "not their own, not what was decided");
    let theirs: Vec<u64> = waiting_for(&world.requester).await?.iter().map(|row| row.id).collect();
    assert_eq!(theirs, [own.id]);

    app.travel_to(decided.expires_at);
    assert!(
        waiting_for(&world.approver).await?.is_empty(),
        "what ran out is not waiting"
    );

    Ok(())
}

#[laravel::test]
async fn the_scheduled_command_expires_requests_nobody_clicked_on(app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let waiting = asked(&world).await?;
    let agreed = asked(&world).await?;
    approve(agreed.id, &world.approver, &agreed.params_sha256)
        .await?
        .expect("approved");
    app.command("support:expire-sessions").await.assert_successful();
    assert_eq!(stored(&waiting).await?.status, ApprovalStatus::Pending, "not yet");

    app.travel_to(agreed.expires_at);
    app.command("support:expire-sessions")
        .await
        .assert_successful()
        .assert_output_contains("2 permintaan persetujuan operasi kedaluwarsa");

    assert_eq!(stored(&waiting).await?.status, ApprovalStatus::Expired);
    assert_eq!(stored(&agreed).await?.status, ApprovalStatus::Expired);
    // The refusal does not wait for the command: what ran out is refused whether it ran or not.
    let late = asked(&world).await?;
    app.travel_to(late.expires_at);
    let outcome = approve(late.id, &world.approver, &late.params_sha256).await?;
    assert_eq!(outcome.err(), Some(ApprovalRefusal::Expired));

    Ok(())
}

// --- carrying an agreed request out ------------------------------------------------------------------

const ADD_ROLE_URL: &str = "http://localhost:4001/api/v1/hrms/support/operations/employees.role.add";

fn hrms_says(status: u16, body: Value) -> HttpFake {
    client::fake().with(
        "localhost:4001/api/v1/hrms/support/operations/*",
        client::response().status(status).json(body),
    )
}

fn hrms_accepts() -> HttpFake {
    hrms_says(
        200,
        json!({
            "data": { "operation": "employees.role.add", "changed": true, "summary": "Peran ditambahkan." },
            "correlation_id": "sup-1",
        }),
    )
}

fn claims_of(sent: &Request) -> Value {
    let token = sent
        .header("authorization")
        .and_then(|value| value.strip_prefix("Bearer "))
        .unwrap_or_default();
    let bytes = URL_SAFE_NO_PAD.decode(token.split('.').nth(1).unwrap()).unwrap();

    serde_json::from_slice(&bytes).unwrap()
}

async fn operations() -> laravel::Result<u64> {
    SupportOperation::query().count().await
}

/// A request that a second person has agreed to, and that the requester may now run.
async fn agreed(world: &World) -> laravel::Result<SupportOperationApproval> {
    let request = asked(world).await?;

    Ok(approve(request.id, &world.approver, &request.params_sha256)
        .await?
        .expect("approved"))
}

#[laravel::test]
async fn an_approved_request_is_carried_out_once_with_the_approval_in_row_and_token(
    _app: Application,
) -> laravel::Result<()> {
    let world = world().await?;
    let request = agreed(&world).await?;
    let http = hrms_accepts();

    let run = carry_out(request.id, &world.requester).await?.expect("carried out");

    assert_eq!(run.status, OperationStatus::Succeeded);
    assert_eq!(run.approval_id, Some(request.id));
    assert_eq!(run.approver_id, Some(world.approver.id));
    assert_eq!(run.operator_id, world.requester.id);
    assert_eq!(run.tenant_id, world.tenant.id);
    assert_eq!(run.operation, "employees.role.add");
    assert_eq!(run.params.0, add_role_params());
    assert_eq!(run.params_sha256, request.params_sha256);
    assert_eq!(run.ticket, "TKT-700");
    assert_eq!(run.risk, OperationRisk::High);

    let used = stored(&request).await?;
    assert_eq!(used.status, ApprovalStatus::Used);
    assert!(used.used_at.is_some());
    let [(sent, _)] = http.recorded().try_into().unwrap_or_else(|_| panic!("one call"));
    assert_eq!(sent.url(), ADD_ROLE_URL);
    let claims = claims_of(&sent);
    assert_eq!(claims["approval"], request.id);
    assert_eq!(claims["approver"], world.approver.public_id.to_string());
    assert_eq!(claims["sub"], world.requester.public_id.to_string());
    assert_eq!(claims["tenant"], world.tenant.public_id.to_string());
    assert_eq!(claims["params_sha256"], request.params_sha256);
    assert_eq!(sent.data()["params"], add_role_params());

    Ok(())
}

#[laravel::test]
async fn the_token_of_an_approved_order_lives_five_minutes_at_most(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let world = world().await?;
    let request = agreed(&world).await?;
    let http = hrms_accepts();

    // Hours after it was agreed, the order that follows still lives the five minutes of any order.
    app.travel(3.hours());
    let run = carry_out(request.id, &world.requester).await?.expect("carried out");

    let [(sent, _)] = http.recorded().try_into().unwrap_or_else(|_| panic!("one call"));
    let claims = claims_of(&sent);
    let (iat, exp) = (claims["iat"].as_i64().unwrap(), claims["exp"].as_i64().unwrap());
    assert_eq!(exp - iat, 300);
    assert_eq!(iat, laravel::now().timestamp().as_second());
    assert_eq!(run.expires_at.as_second(), exp);

    Ok(())
}

#[laravel::test]
async fn a_request_used_twice_is_refused_and_signs_no_second_token(_app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let request = agreed(&world).await?;
    let http = hrms_accepts();

    carry_out(request.id, &world.requester).await?.expect("carried out");
    let again = carry_out(request.id, &world.requester).await?;

    assert_eq!(again.err(), Some(ApprovalRefusal::Order(Refusal::ApprovalAlreadyUsed)));
    assert_eq!(operations().await?, 1);
    http.assert_sent_count(1);
    assert_eq!(stored(&request).await?.status, ApprovalStatus::Used);

    Ok(())
}

#[laravel::test]
async fn two_runs_at_once_sign_exactly_one_token(_app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let request = agreed(&world).await?;
    let http = hrms_accepts();

    let (a, b) = tokio::join!(
        carry_out(request.id, &world.requester),
        carry_out(request.id, &world.requester)
    );
    let (a, b) = (a?, b?);

    assert!(a.is_ok() ^ b.is_ok(), "exactly one run, got {a:?} and {b:?}");
    let loser = if a.is_ok() { b } else { a };
    assert_eq!(loser.err(), Some(ApprovalRefusal::Order(Refusal::ApprovalAlreadyUsed)));
    assert_eq!(operations().await?, 1);
    http.assert_sent_count(1);
    assert_eq!(stored(&request).await?.status, ApprovalStatus::Used);

    Ok(())
}

#[laravel::test]
async fn an_approval_after_expiry_is_refused_and_not_used(app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let request = agreed(&world).await?;
    let http = hrms_accepts();

    // The last second it still runs is not tried here: the second it stops is.
    app.travel_to(request.expires_at);
    let outcome = carry_out(request.id, &world.requester).await?;

    assert_eq!(outcome.err(), Some(ApprovalRefusal::Expired));
    assert_eq!(stored(&request).await?.status, ApprovalStatus::Expired);
    assert_eq!(operations().await?, 0);
    http.assert_nothing_sent();
    let again = carry_out(request.id, &world.requester).await?;
    assert_eq!(again.err(), Some(ApprovalRefusal::Expired));

    Ok(())
}

#[laravel::test]
async fn the_last_second_before_expiry_still_runs(app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let request = agreed(&world).await?;
    let _http = hrms_accepts();

    app.travel_to(request.expires_at.minus(1.second()));

    assert!(carry_out(request.id, &world.requester).await?.is_ok());

    Ok(())
}

#[laravel::test]
async fn an_approval_of_tenant_a_cannot_run_on_tenant_b(_app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let other = tenant_named("maju-lain").await?;
    let request = agreed(&world).await?;
    let http = hrms_accepts();

    // The order is for the tenant of the agreement, whoever asks it of another.
    let wrong = issue_with(
        &world.requester,
        &other,
        &add_role(),
        Some(Approval::of(&request).expect("an agreement")),
    )
    .await?;
    assert_eq!(wrong.err(), Some(Refusal::ApprovalMismatch));
    assert_eq!(operations().await?, 0);

    carry_out(request.id, &world.requester).await?.expect("carried out");

    let run = SupportOperation::query().first_or_fail().await?;
    assert_eq!(run.tenant_id, world.tenant.id);
    http.assert_sent(|sent| sent.data()["tenant"] == world.tenant.public_id.to_string());
    http.assert_not_sent(|sent| sent.data()["tenant"] == other.public_id.to_string());

    Ok(())
}

#[laravel::test]
async fn a_request_whose_params_hash_differs_from_the_approval_is_refused(_app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let request = agreed(&world).await?;
    let http = hrms_accepts();
    let other = json!({ "employee_number": "E-002", "role": "hr_manager" });

    // Other parameters than the ones that were agreed to.
    let approval = {
        let mut request = request.clone();
        request.params_sha256 = params_sha256(&other);
        Approval::of(&request).expect("an agreement")
    };
    let wrong = issue_with(&world.requester, &world.tenant, &add_role(), Some(approval)).await?;
    assert_eq!(wrong.err(), Some(Refusal::ApprovalMismatch));
    let changed = request_of("employees.role.add", other.clone());
    let wrong = issue_with(
        &world.requester,
        &world.tenant,
        &changed,
        Some(Approval::of(&request).expect("an agreement")),
    )
    .await?;
    assert_eq!(wrong.err(), Some(Refusal::ApprovalMismatch));
    assert_eq!(operations().await?, 0);

    // A row whose parameters are not the ones its hash was made for is not carried out either.
    let mut forged = create!(SupportOperationApproval {
        tenant_id: world.tenant.id,
        requester_id: world.requester.id,
        operation: "employees.role.add",
        params: Json(other),
        params_sha256: params_sha256(&add_role_params()),
        ticket: "TKT-700",
        reason: "Karyawan dipindahkan ke divisi SDM dan butuh peran baru",
        risk: OperationRisk::High,
        status: ApprovalStatus::Pending,
        expires_at: laravel::now().plus(4.hours()).timestamp(),
    })
    .await?;
    forged.approver_id = Some(world.approver.id);
    forged.decided_at = Some(laravel::now().timestamp());
    assert!(
        forged
            .advance(ApprovalStatus::Pending, ApprovalStatus::Approved)
            .await?
    );
    let outcome = carry_out(forged.id, &world.requester).await?;
    assert_eq!(outcome.err(), Some(ApprovalRefusal::HashChanged));
    assert_eq!(stored(&forged).await?.status, ApprovalStatus::Approved);
    assert_eq!(operations().await?, 0);
    http.assert_nothing_sent();

    Ok(())
}

#[laravel::test]
async fn only_the_requester_can_carry_it_out(_app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let request = agreed(&world).await?;
    let http = hrms_accepts();
    let admin = member(SupportRole::Admin).await?;
    let colleague = member(SupportRole::Operator).await?;

    for person in [&world.approver, &admin, &colleague] {
        let outcome = carry_out(request.id, person).await?;

        assert_eq!(outcome.err(), Some(ApprovalRefusal::NotTheRequester));
    }
    assert_eq!(stored(&request).await?.status, ApprovalStatus::Approved);
    assert_eq!(operations().await?, 0);
    http.assert_nothing_sent();

    Ok(())
}

#[laravel::test]
async fn a_request_not_yet_approved_or_rejected_or_cancelled_cannot_be_carried_out(
    _app: Application,
) -> laravel::Result<()> {
    let world = world().await?;
    let http = hrms_accepts();
    let pending = asked(&world).await?;
    let rejected = asked(&world).await?;
    reject(rejected.id, &world.approver, "Tidak sesuai tiket")
        .await?
        .expect("rejected");
    let cancelled = agreed(&world).await?;
    assert!(cancel(cancelled.id, &world.requester).await?);

    for request in [&pending, &rejected, &cancelled] {
        let outcome = carry_out(request.id, &world.requester).await?;

        assert_eq!(
            outcome.err(),
            Some(ApprovalRefusal::NotApproved),
            "{:?}",
            request.status
        );
    }
    assert_eq!(operations().await?, 0);
    http.assert_nothing_sent();
    assert_eq!(stored(&pending).await?.status, ApprovalStatus::Pending);

    Ok(())
}

#[laravel::test]
async fn an_approver_revoked_after_the_click_stops_the_order_and_keeps_the_approval_unspent(
    _app: Application,
) -> laravel::Result<()> {
    let world = world().await?;
    let request = agreed(&world).await?;
    let http = hrms_accepts();
    let mut approver = world.approver.clone();

    // Each way the approver may stop being one between their click and the requester's.
    update!(approver {
        support_role: None::<SupportRole>
    })
    .await?;
    let outcome = carry_out(request.id, &world.requester).await?;
    assert_eq!(outcome.err(), Some(ApprovalRefusal::Order(Refusal::ApproverNotAllowed)));
    update!(approver {
        support_role: SupportRole::Approver,
        two_factor_confirmed_at: None::<Timestamp>
    })
    .await?;
    let outcome = carry_out(request.id, &world.requester).await?;
    assert_eq!(outcome.err(), Some(ApprovalRefusal::Order(Refusal::ApproverNotAllowed)));
    update!(approver {
        two_factor_confirmed_at: laravel::now(),
        suspended_at: laravel::now()
    })
    .await?;
    let outcome = carry_out(request.id, &world.requester).await?;
    assert_eq!(outcome.err(), Some(ApprovalRefusal::Order(Refusal::ApproverNotAllowed)));
    update!(approver {
        support_role: SupportRole::Operator,
        suspended_at: None::<Timestamp>
    })
    .await?;
    let outcome = carry_out(request.id, &world.requester).await?;
    assert_eq!(outcome.err(), Some(ApprovalRefusal::Order(Refusal::ApproverNotAllowed)));

    // Nothing was signed or sent, and the agreement is still there, clearly approved.
    assert_eq!(operations().await?, 0);
    http.assert_nothing_sent();
    let kept = stored(&request).await?;
    assert_eq!(kept.status, ApprovalStatus::Approved);
    assert_eq!(kept.used_at, None);

    // Once the approver is an approver again, it runs: it was never burnt.
    update!(approver {
        support_role: SupportRole::Approver
    })
    .await?;
    assert!(carry_out(request.id, &world.requester).await?.is_ok());

    Ok(())
}

#[laravel::test]
async fn a_requester_who_lost_the_role_cannot_carry_it_out(_app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let request = agreed(&world).await?;
    let http = hrms_accepts();
    let mut requester = world.requester.clone();

    update!(requester {
        support_role: None::<SupportRole>
    })
    .await?;
    assert!(carry_out(request.id, &world.requester).await.is_err(), "no role");
    update!(requester {
        support_role: SupportRole::Operator,
        two_factor_confirmed_at: None::<Timestamp>
    })
    .await?;
    assert!(carry_out(request.id, &world.requester).await.is_err(), "no second step");
    update!(requester {
        two_factor_confirmed_at: laravel::now(),
        suspended_at: laravel::now()
    })
    .await?;
    assert!(carry_out(request.id, &world.requester).await.is_err(), "suspended");

    assert_eq!(stored(&request).await?.status, ApprovalStatus::Approved);
    assert_eq!(operations().await?, 0);
    http.assert_nothing_sent();

    Ok(())
}

#[laravel::test]
async fn a_tenant_that_stopped_being_ready_stops_the_order_and_keeps_the_approval_unspent(
    _app: Application,
) -> laravel::Result<()> {
    let world = world().await?;
    let request = agreed(&world).await?;
    let http = hrms_accepts();
    let mut tenant = world.tenant.clone();

    update!(tenant {
        status: TenantStatus::Suspended
    })
    .await?;
    let outcome = carry_out(request.id, &world.requester).await?;
    assert_eq!(outcome.err(), Some(ApprovalRefusal::Order(Refusal::TenantNotReady)));
    assert_eq!(stored(&request).await?.status, ApprovalStatus::Approved);
    assert_eq!(operations().await?, 0);
    http.assert_nothing_sent();

    update!(tenant {
        status: TenantStatus::Active
    })
    .await?;
    assert!(carry_out(request.id, &world.requester).await?.is_ok());
    http.assert_sent_count(1);

    Ok(())
}

#[laravel::test]
async fn a_process_that_died_between_the_row_and_the_used_mark_is_repaired_without_a_second_token(
    _app: Application,
) -> laravel::Result<()> {
    let world = world().await?;
    let request = agreed(&world).await?;
    let http = hrms_accepts();

    // The order was signed and its row written, and the process went down before anything else.
    issue_with(
        &world.requester,
        &world.tenant,
        &add_role(),
        Some(Approval::of(&request).expect("an agreement")),
    )
    .await?
    .expect("signed");
    assert_eq!(operations().await?, 1);
    assert_eq!(stored(&request).await?.status, ApprovalStatus::Approved);

    let outcome = carry_out(request.id, &world.requester).await?;

    assert_eq!(
        outcome.err(),
        Some(ApprovalRefusal::Order(Refusal::ApprovalAlreadyUsed))
    );
    assert_eq!(operations().await?, 1, "no second order");
    http.assert_nothing_sent();
    let repaired = stored(&request).await?;
    assert_eq!(repaired.status, ApprovalStatus::Used);
    assert!(repaired.used_at.is_some());

    Ok(())
}

#[laravel::test]
async fn a_timeout_from_hrms_still_spends_the_approval_and_is_never_retried(_app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let request = agreed(&world).await?;
    let http = client::fake().with("localhost:4001/*", client::failed_connection());

    let run = carry_out(request.id, &world.requester).await?.expect("carried out");

    assert_eq!(run.status, OperationStatus::Unknown);
    assert_eq!(stored(&request).await?.status, ApprovalStatus::Used);
    let again = carry_out(request.id, &world.requester).await?;
    assert_eq!(again.err(), Some(ApprovalRefusal::Order(Refusal::ApprovalAlreadyUsed)));
    http.assert_sent_count(1);
    assert_eq!(operations().await?, 1);

    Ok(())
}

#[laravel::test]
async fn an_answer_of_refusal_from_hrms_spends_the_approval_too(_app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let request = agreed(&world).await?;
    let http = hrms_says(
        404,
        json!({ "error": { "code": "employee_not_found", "message": "Tidak ada." }, "correlation_id": "sup-1" }),
    );

    let run = carry_out(request.id, &world.requester).await?.expect("carried out");

    assert_eq!(run.status, OperationStatus::Refused);
    assert_eq!(stored(&request).await?.status, ApprovalStatus::Used);
    http.assert_sent_count(1);
    let again = carry_out(request.id, &world.requester).await?;
    assert_eq!(again.err(), Some(ApprovalRefusal::Order(Refusal::ApprovalAlreadyUsed)));

    Ok(())
}

#[laravel::test]
async fn a_request_whose_order_was_signed_is_never_cancelled_or_expired_only_marked_used(
    app: Application,
) -> laravel::Result<()> {
    let world = world().await?;
    let _http = hrms_accepts();

    // The process went down after the order was signed and before the request was marked used.
    let taken_back = agreed(&world).await?;
    issue_with(
        &world.requester,
        &world.tenant,
        &add_role(),
        Some(Approval::of(&taken_back).expect("an agreement")),
    )
    .await?
    .expect("signed");
    assert!(
        !cancel(taken_back.id, &world.requester).await?,
        "an order went out on it"
    );
    assert_eq!(stored(&taken_back).await?.status, ApprovalStatus::Used);

    let lapsing = agreed(&world).await?;
    issue_with(
        &world.requester,
        &world.tenant,
        &add_role(),
        Some(Approval::of(&lapsing).expect("an agreement")),
    )
    .await?
    .expect("signed");
    app.travel_to(lapsing.expires_at);
    assert_eq!(expire_due().await?, 0, "it was used, not lost");
    assert_eq!(stored(&lapsing).await?.status, ApprovalStatus::Used);
    assert_eq!(audit_count("support_operation_approval_expired").await?, 0);

    // Clicked after the hour, it says what happened and not that it ran out.
    let stale = agreed(&world).await?;
    app.travel_to(stale.expires_at.minus(1.minute()));
    issue_with(
        &world.requester,
        &world.tenant,
        &add_role(),
        Some(Approval::of(&stale).expect("an agreement")),
    )
    .await?
    .expect("signed");
    app.travel_to(stale.expires_at);
    let outcome = carry_out(stale.id, &world.requester).await?;
    assert_eq!(
        outcome.err(),
        Some(ApprovalRefusal::Order(Refusal::ApprovalAlreadyUsed))
    );
    assert_eq!(stored(&stale).await?.status, ApprovalStatus::Used);

    Ok(())
}

// --- added by the mutation test of S3b: each of these fails against one removed check --------------------

#[laravel::test]
async fn rejections_and_approvals_racing_for_one_request_decide_it_exactly_once(
    _app: Application,
) -> laravel::Result<()> {
    let world = world().await?;
    let request = asked(&world).await?;
    let second = member(SupportRole::Admin).await?;
    let third = member(SupportRole::Approver).await?;

    let (a, b, c) = tokio::join!(
        reject(request.id, &world.approver, "Bukan peran yang disebut di tiket"),
        reject(request.id, &second, "Tiket belum disetujui atasan"),
        approve(request.id, &third, &request.params_sha256)
    );
    let outcomes = [a?, b?, c?];

    let winners: Vec<&SupportOperationApproval> = outcomes.iter().filter_map(|outcome| outcome.as_ref().ok()).collect();
    assert_eq!(winners.len(), 1, "exactly one decision wins: {outcomes:?}");
    assert!(
        outcomes
            .iter()
            .filter_map(|outcome| outcome.as_ref().err())
            .all(|refusal| *refusal == ApprovalRefusal::AlreadyDecided)
    );
    let kept = stored(&request).await?;
    assert_eq!(kept.status, winners[0].status);
    assert_eq!(kept.approver_id, winners[0].approver_id);
    assert_eq!(kept.decision_note, winners[0].decision_note);

    Ok(())
}

#[laravel::test]
async fn two_rejections_at_once_decide_exactly_once(_app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let request = asked(&world).await?;
    let second = member(SupportRole::Admin).await?;

    let (a, b) = tokio::join!(
        reject(request.id, &world.approver, "Bukan peran yang disebut di tiket"),
        reject(request.id, &second, "Tiket belum disetujui atasan")
    );
    let (a, b) = (a?, b?);

    assert!(a.is_ok() ^ b.is_ok(), "exactly one rejection wins: {a:?} and {b:?}");
    let loser = if a.is_ok() { b } else { a };
    assert_eq!(loser.err(), Some(ApprovalRefusal::AlreadyDecided));
    let kept = stored(&request).await?;
    assert_eq!(kept.status, ApprovalStatus::Rejected);
    assert!(kept.approver_id == Some(world.approver.id) || kept.approver_id == Some(second.id));

    Ok(())
}

#[laravel::test]
async fn a_request_already_decided_is_said_so_even_when_its_time_is_up(app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let request = agreed(&world).await?;
    let second = member(SupportRole::Approver).await?;

    app.travel_to(request.expires_at);
    let approved = approve(request.id, &second, &request.params_sha256).await?;
    let rejected = reject(request.id, &second, "Berubah pikiran").await?;

    assert_eq!(approved.err(), Some(ApprovalRefusal::AlreadyDecided));
    assert_eq!(rejected.err(), Some(ApprovalRefusal::AlreadyDecided));
    let kept = stored(&request).await?;
    assert_eq!(
        kept.status,
        ApprovalStatus::Approved,
        "a decision attempt does not end it"
    );
    assert_eq!(kept.approver_id, Some(world.approver.id));
    assert_eq!(audit_count("support_operation_approval_expired").await?, 0);

    Ok(())
}

#[laravel::test]
async fn a_used_request_says_so_whatever_else_is_wrong_by_then(_app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let request = agreed(&world).await?;
    let http = hrms_accepts();
    let mut tenant = world.tenant.clone();

    carry_out(request.id, &world.requester).await?.expect("carried out");
    update!(tenant {
        status: TenantStatus::Suspended
    })
    .await?;
    let again = carry_out(request.id, &world.requester).await?;

    assert_eq!(
        again.err(),
        Some(ApprovalRefusal::Order(Refusal::ApprovalAlreadyUsed)),
        "the status of the request answers before anything else about the tenant"
    );
    assert_eq!(operations().await?, 1);
    http.assert_sent_count(1);
    assert_eq!(stored(&request).await?.status, ApprovalStatus::Used);

    Ok(())
}

#[laravel::test]
async fn an_expired_request_never_runs_even_if_the_clock_goes_back(app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let request = agreed(&world).await?;
    let http = hrms_accepts();

    app.travel_to(request.expires_at);
    let late = carry_out(request.id, &world.requester).await?;
    assert_eq!(late.err(), Some(ApprovalRefusal::Expired));
    assert_eq!(stored(&request).await?.status, ApprovalStatus::Expired);

    // Two servers' clocks can disagree: the request was marked on one of them, and is read on the other.
    app.travel_to(request.expires_at.minus(2.hours()));
    let again = carry_out(request.id, &world.requester).await?;

    assert_eq!(again.err(), Some(ApprovalRefusal::Expired));
    assert_eq!(stored(&request).await?.status, ApprovalStatus::Expired);
    assert_eq!(operations().await?, 0);
    http.assert_nothing_sent();

    Ok(())
}

#[laravel::test]
async fn the_queue_of_an_approver_holds_only_what_is_still_pending(_app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let pending = asked(&world).await?;
    let approved = agreed(&world).await?;
    let cancelled = agreed(&world).await?;
    assert!(cancel(cancelled.id, &world.requester).await?);
    let rejected = asked(&world).await?;
    reject(rejected.id, &world.approver, "Tidak sesuai tiket")
        .await?
        .expect("rejected");
    let mut used = agreed(&world).await?;
    used.used_at = Some(laravel::now().timestamp());
    assert!(used.advance(ApprovalStatus::Approved, ApprovalStatus::Used).await?);

    let waiting: Vec<u64> = waiting_for(&world.approver).await?.iter().map(|row| row.id).collect();

    assert_eq!(
        waiting,
        [pending.id],
        "not {} (approved), {} (cancelled), {} (rejected) or {} (used)",
        approved.id,
        cancelled.id,
        rejected.id,
        used.id
    );

    Ok(())
}
