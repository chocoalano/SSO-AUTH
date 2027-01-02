//! The order the platform signs to make a tenant's application carry out a named operation: who may
//! ask for it, what the token says, how long it lives, and what a second person's agreement must
//! match. Nothing is signed and nothing is written until every check has passed.

use app::actions::{oauth, oidc};
use app::models::{
    ApplicationStatus, ApprovalStatus, OauthClient, OperationRisk, OperationStatus, SigningKey, SupportOperation,
    SupportOperationApproval, SupportRole, Tenant, TenantApplication, TenantStatus, User,
};
use app::tenancy::support::operation_approvals::{self, expire_due};
use app::tenancy::support::operation_catalog::params_sha256;
use app::tenancy::support::operation_token::{Approval, OperationRequest, Refusal, hrms_client, issue, issue_with};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use serde_json::{Value, json};

const SECRET: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
const EVENTS: &str = "http://localhost:4001/api/sso-sas/events";

struct World {
    tenant: Tenant,
    operator: User,
    client: OauthClient,
}

async fn member(role: SupportRole) -> laravel::Result<User> {
    let user = User::factory().with_two_factor(SECRET).support(role).create().await?;

    User::find_or_fail(user.id).await
}

async fn hrms_client_at(events: Option<&str>) -> laravel::Result<OauthClient> {
    let (client, _) =
        oauth::register_client("HRMS", &["http://localhost:4001/callback".to_owned()], None, true).await?;
    let client = oauth::link_to_application(client, "hrms", None).await?;

    oauth::set_notification_uris(client, None, events).await
}

/// A tenant whose database is ready and that has HRMS, without provisioning anything: this lane
/// never reaches the tenant's database.
async fn tenant_named(slug: &str) -> laravel::Result<Tenant> {
    let tenant = create!(Tenant {
        name: "PT Maju Jaya",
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

async fn world() -> laravel::Result<World> {
    Ok(World {
        tenant: tenant_named("maju-jaya").await?,
        operator: member(SupportRole::Operator).await?,
        client: hrms_client_at(Some(EVENTS)).await?,
    })
}

fn request(operation: &str, params: Value) -> OperationRequest {
    OperationRequest {
        operation: operation.to_owned(),
        ticket: "TKT-400".to_owned(),
        reason: "Karyawan pindah divisi dan tidak lagi mengelola cuti".to_owned(),
        params,
    }
}

fn remove_role() -> OperationRequest {
    request(
        "employees.role.remove",
        json!({ "employee_number": "E-001", "role": "hr_officer" }),
    )
}

fn add_role() -> OperationRequest {
    request(
        "employees.role.add",
        json!({ "employee_number": "E-001", "role": "hr_manager" }),
    )
}

/// What a request says, changed in memory only, as what would be made of a row someone had written by
/// hand: the database still says what it said.
fn altered(request: &SupportOperationApproval, change: impl FnOnce(&mut SupportOperationApproval)) -> Approval {
    let mut request = request.clone();
    change(&mut request);

    Approval::of(&request).expect("an agreement")
}

/// A request for `add_role` that `approver` has agreed to, as the database has it.
async fn agreed(world: &World, approver: &User) -> laravel::Result<SupportOperationApproval> {
    let asked = operation_approvals::request(&world.operator, &world.tenant, &add_role())
        .await?
        .expect("asked");

    Ok(operation_approvals::approve(asked.id, approver, &asked.params_sha256)
        .await?
        .expect("agreed"))
}

fn part(token: &str, index: usize) -> Value {
    let bytes = URL_SAFE_NO_PAD.decode(token.split('.').nth(index).unwrap()).unwrap();

    serde_json::from_slice(&bytes).unwrap()
}

async fn rows() -> laravel::Result<u64> {
    SupportOperation::query().count().await
}

#[laravel::test]
async fn the_token_is_signed_by_the_current_platform_key_and_typed_support_jwt(
    _app: Application,
) -> laravel::Result<()> {
    let world = world().await?;
    let issued = issue(&world.operator, &world.tenant, &remove_role())
        .await?
        .expect("issued");

    let header = part(&issued.token, 0);
    let key = SigningKey::query()
        .order_by(SigningKey::id.desc())
        .first()
        .await?
        .expect("a key");
    assert_eq!(header["alg"], "RS256");
    assert_eq!(header["typ"], "support+jwt");
    assert_eq!(header["kid"], key.kid);

    assert!(
        oidc::read_own(&issued.token).await?.is_some(),
        "the platform's own signature checks"
    );
    let mut forged: Vec<&str> = issued.token.split('.').collect();
    let other = part(&issued.token, 1);
    let mut changed = other.clone();
    changed["operation"] = json!("employees.role.add");
    let payload = URL_SAFE_NO_PAD.encode(changed.to_string());
    forged[1] = &payload;
    assert!(
        oidc::read_own(&forged.join(".")).await?.is_none(),
        "a changed claim breaks it"
    );

    Ok(())
}

#[laravel::test]
async fn the_claims_are_the_ones_the_spec_names_plus_params_hash_run_and_name(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let world = world().await?;
    let issued = issue(&world.operator, &world.tenant, &remove_role())
        .await?
        .expect("issued");
    let claims = part(&issued.token, 1);
    let run = &issued.run;

    let mut names: Vec<&str> = claims.as_object().unwrap().keys().map(String::as_str).collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "approval",
            "approver",
            "aud",
            "exp",
            "iat",
            "iss",
            "jti",
            "name",
            "operation",
            "params_sha256",
            "reason",
            "run",
            "sub",
            "tenant",
            "ticket"
        ]
    );
    assert_eq!(claims["iss"], oidc::issuer());
    assert_eq!(claims["sub"], world.operator.public_id.to_string());
    assert_eq!(claims["name"], world.operator.name);
    assert_eq!(claims["tenant"], world.tenant.public_id.to_string());
    assert_eq!(claims["operation"], "employees.role.remove");
    assert_eq!(claims["ticket"], "TKT-400");
    assert_eq!(claims["reason"], "Karyawan pindah divisi dan tidak lagi mengelola cuti");
    assert_eq!(claims["approval"], Value::Null);
    assert_eq!(claims["approver"], Value::Null, "no agreement, nobody named");
    assert_eq!(claims["run"], run.id);
    assert_eq!(claims["jti"], run.jti);

    assert_eq!(run.status, OperationStatus::Issued);
    assert_eq!(run.operator_id, world.operator.id);
    assert_eq!(run.tenant_id, world.tenant.id);
    assert_eq!(run.risk, OperationRisk::Medium);
    assert_eq!(run.approval_id, None);

    Ok(())
}

#[laravel::test]
async fn the_token_lives_five_minutes_at_most(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let world = world().await?;
    let issued = issue(&world.operator, &world.tenant, &remove_role())
        .await?
        .expect("issued");
    let claims = part(&issued.token, 1);
    let (iat, exp) = (claims["iat"].as_i64().unwrap(), claims["exp"].as_i64().unwrap());

    assert_eq!(exp - iat, 300);
    assert_eq!(iat, laravel::now().timestamp().as_second());
    assert_eq!(issued.run.expires_at.as_second(), exp);

    Ok(())
}

#[laravel::test]
async fn every_token_has_a_new_jti_and_a_row_with_the_same_jti(_app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let first = issue(&world.operator, &world.tenant, &remove_role())
        .await?
        .expect("issued");
    let second = issue(&world.operator, &world.tenant, &remove_role())
        .await?
        .expect("issued");

    assert_ne!(first.run.jti, second.run.jti);
    assert_ne!(first.run.id, second.run.id);
    assert!(first.run.jti.len() >= 32);
    for issued in [&first, &second] {
        assert_eq!(part(&issued.token, 1)["jti"], issued.run.jti);
        let stored = SupportOperation::find_or_fail(issued.run.id).await?;
        assert_eq!(stored.jti, issued.run.jti);
        assert!(!stored.operation.is_empty());
    }
    assert_eq!(rows().await?, 2);

    Ok(())
}

#[laravel::test]
async fn no_token_is_stored_anywhere_in_the_row(_app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let issued = issue(&world.operator, &world.tenant, &remove_role())
        .await?
        .expect("issued");
    let stored = SupportOperation::find_or_fail(issued.run.id).await?;
    let everything = serde_json::to_string(&stored).unwrap();

    assert!(!everything.contains(&issued.token));
    assert!(
        !everything.contains(issued.token.split('.').nth(2).unwrap()),
        "not even its signature"
    );

    Ok(())
}

#[laravel::test]
async fn audience_is_the_hrms_client_id(_app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let (other, _) =
        oauth::register_client("E-REKRUT", &["http://localhost:4002/callback".to_owned()], None, true).await?;
    oauth::link_to_application(other, "e-rekrut", None).await.ok();

    let issued = issue(&world.operator, &world.tenant, &remove_role())
        .await?
        .expect("issued");

    assert_eq!(part(&issued.token, 1)["aud"], world.client.client_id);

    let found = hrms_client().await?.expect("the client");
    assert_eq!(found.id, world.client.id);

    Ok(())
}

#[laravel::test]
async fn params_in_the_row_and_hash_in_the_token_agree(_app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let issued = issue(
        &world.operator,
        &world.tenant,
        &request(
            "employees.role.remove",
            json!({ "role": "hr_officer", "employee_number": "E-001" }),
        ),
    )
    .await?
    .expect("issued");
    let claims = part(&issued.token, 1);

    assert_eq!(
        issued.run.params.0,
        json!({ "employee_number": "E-001", "role": "hr_officer" })
    );
    assert_eq!(issued.run.params_sha256, params_sha256(&issued.run.params.0));
    assert_eq!(claims["params_sha256"], issued.run.params_sha256);

    Ok(())
}

#[laravel::test]
async fn a_person_without_the_role_a_suspended_one_or_one_without_two_factor_is_refused(
    _app: Application,
) -> laravel::Result<()> {
    let world = world().await?;
    let nobody = User::factory().with_two_factor(SECRET).create().await?;
    let no_second_step = User::factory().support(SupportRole::Operator).create().await?;
    let suspended = member(SupportRole::Operator).await?;
    update!(User::query().filter(User::id.eq(suspended.id)) { suspended_at: laravel::now() }).await?;

    for person in [&nobody, &no_second_step, &suspended] {
        assert!(issue(person, &world.tenant, &remove_role()).await.is_err());
        assert!(issue_with(person, &world.tenant, &remove_role(), None).await.is_err());
    }

    // Read again each time: the copy in hand says the role is still there.
    let stale = world.operator.clone();
    clear_role(&world.operator).await?;
    assert!(issue(&stale, &world.tenant, &remove_role()).await.is_err());
    assert_eq!(rows().await?, 0);

    Ok(())
}

async fn clear_role(user: &User) -> laravel::Result<()> {
    update!(User::query().filter(User::id.eq(user.id)) { support_role: None::<SupportRole> }).await?;

    Ok(())
}

#[laravel::test]
async fn a_tenant_that_is_not_active_or_has_no_hrms_or_no_database_is_refused(
    _app: Application,
) -> laravel::Result<()> {
    let world = world().await?;
    let request = remove_role();

    let suspended = tenant_named("ditangguhkan").await?;
    update!(Tenant::query().filter(Tenant::id.eq(suspended.id)) { status: TenantStatus::Suspended }).await?;
    let provisioning = tenant_named("masih-dibuat").await?;
    update!(Tenant::query().filter(Tenant::id.eq(provisioning.id)) { status: TenantStatus::Provisioning }).await?;
    let no_database = tenant_named("tanpa-database").await?;
    update!(Tenant::query().filter(Tenant::id.eq(no_database.id)) { database_name: None::<String> }).await?;
    let no_hrms = create!(Tenant {
        name: "PT Tanpa HRMS",
        slug: "tanpa-hrms",
        status: TenantStatus::Active,
        database_name: Some("db_tanpa_hrms"),
    })
    .await?;
    let other_app = tenant_named("aplikasi-lain").await?;
    update!(TenantApplication::query().filter(TenantApplication::tenant_id.eq(other_app.id)) { app_code: "payroll" })
        .await?;
    let failed_app = tenant_named("hrms-gagal").await?;
    update!(TenantApplication::query().filter(TenantApplication::tenant_id.eq(failed_app.id)) {
        status: ApplicationStatus::Failed
    })
    .await?;
    let off = tenant_named("hrms-mati").await?;
    update!(TenantApplication::query().filter(TenantApplication::tenant_id.eq(off.id)) {
        status: ApplicationStatus::Disabled,
        disabled_at: laravel::now()
    })
    .await?;

    for tenant in [
        &suspended,
        &provisioning,
        &no_database,
        &no_hrms,
        &other_app,
        &failed_app,
        &off,
    ] {
        let outcome = issue_with(&world.operator, tenant, &request, None).await?;
        assert_eq!(outcome.err(), Some(Refusal::TenantNotReady), "{}", tenant.slug);
    }

    // The copy in hand says the tenant is fine; the database says it is not.
    let stale = world.tenant.clone();
    update!(Tenant::query().filter(Tenant::id.eq(world.tenant.id)) { status: TenantStatus::Suspended }).await?;
    let outcome = issue_with(&world.operator, &stale, &request, None).await?;
    assert_eq!(outcome.err(), Some(Refusal::TenantNotReady));
    assert_eq!(rows().await?, 0);

    Ok(())
}

#[laravel::test]
async fn no_hrms_client_with_an_address_is_refused(_app: Application) -> laravel::Result<()> {
    let tenant = tenant_named("maju-jaya").await?;
    let operator = member(SupportRole::Operator).await?;
    let ask = async || issue_with(&operator, &tenant, &remove_role(), None).await;

    assert_eq!(
        ask().await?.err(),
        Some(Refusal::NoApplicationAddress),
        "no client at all"
    );

    let silent = hrms_client_at(None).await?;
    assert_eq!(
        ask().await?.err(),
        Some(Refusal::NoApplicationAddress),
        "a client that listens nowhere"
    );

    oauth::set_notification_uris(silent.clone(), None, Some(EVENTS)).await?;
    assert!(ask().await?.is_ok(), "now it listens");

    oauth::disable(silent.clone()).await?;
    assert_eq!(
        ask().await?.err(),
        Some(Refusal::NoApplicationAddress),
        "a switched-off client"
    );
    update!(OauthClient::query().filter(OauthClient::id.eq(silent.id)) { disabled_at: None::<laravel::time::Timestamp> }).await?;
    assert!(ask().await?.is_ok(), "switched on again");

    // A public client cannot be the one that holds the secret of an application.
    update!(OauthClient::query().filter(OauthClient::id.eq(silent.id)) { secret_hash: None::<String> }).await?;
    assert_eq!(
        ask().await?.err(),
        Some(Refusal::NoApplicationAddress),
        "a client without a secret"
    );

    // Two clients of the application: it is not clear whom the order is for.
    update!(OauthClient::query().filter(OauthClient::id.eq(silent.id)) { secret_hash: Some("abc".to_owned()) }).await?;
    assert!(ask().await?.is_ok());
    hrms_client_at(Some("http://localhost:4009/api/sso-sas/events")).await?;
    assert_eq!(
        ask().await?.err(),
        Some(Refusal::NoApplicationAddress),
        "two clients of one application"
    );

    // Addresses that are not http or https are not addresses to call.
    assert!(hrms_client().await?.is_none());
    assert_eq!(rows().await?, 3);

    Ok(())
}

#[laravel::test]
async fn ticket_reason_and_params_are_validated_before_anything_is_signed(_app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let with = |change: &dyn Fn(&mut OperationRequest)| {
        let mut request = remove_role();
        change(&mut request);

        request
    };
    let cases = [
        with(&|r| r.ticket = String::new()),
        with(&|r| r.ticket = "   ".to_owned()),
        with(&|r| r.ticket = "T".repeat(121)),
        with(&|r| r.reason = String::new()),
        with(&|r| r.reason = "terlalu pendek".to_owned()),
        with(&|r| r.reason = format!("{:<19}", "sembilan belas").trim().to_owned()),
        with(&|r| r.reason = "a".repeat(1_001)),
        with(&|r| r.operation = "employees.role.promote".to_owned()),
        with(&|r| r.operation = String::new()),
        with(&|r| r.params = json!({ "employee_number": "E-001" })),
        with(&|r| r.params = json!({ "employee_number": "E-001", "role": "admin" })),
        with(&|r| r.params = json!({ "employee_number": "E-001", "role": "hr_officer", "tenant": "lain" })),
        with(&|r| r.params = json!({ "employee_number": " E-001", "role": "hr_officer" })),
        with(&|r| r.params = json!(null)),
    ];

    for bad in &cases {
        assert!(
            issue(&world.operator, &world.tenant, bad).await.is_err(),
            "{:?} {:?}",
            bad.operation,
            bad.params
        );
        assert!(issue_with(&world.operator, &world.tenant, bad, None).await.is_err());
    }
    assert_eq!(rows().await?, 0, "nothing was written");

    // The edges that are fine.
    for good in [
        with(&|r| r.ticket = "T".repeat(120)),
        with(&|r| r.reason = "a".repeat(1_000)),
        with(&|r| r.reason = format!("  {}  ", "a".repeat(20))),
    ] {
        assert!(issue(&world.operator, &world.tenant, &good).await?.is_ok());
    }
    let trimmed = SupportOperation::query()
        .order_by(SupportOperation::id.desc())
        .first()
        .await?
        .unwrap();
    assert_eq!(trimmed.reason, "a".repeat(20), "spaces around the reason are not kept");

    Ok(())
}

#[laravel::test]
async fn an_operation_that_needs_approval_is_refused_without_one(_app: Application) -> laravel::Result<()> {
    let world = world().await?;

    let outcome = issue_with(&world.operator, &world.tenant, &add_role(), None).await?;

    assert_eq!(outcome.err(), Some(Refusal::NeedsApproval));
    assert_eq!(rows().await?, 0);

    Ok(())
}

#[laravel::test]
async fn a_risky_operation_run_directly_is_refused_and_points_to_the_approval_request(
    _app: Application,
) -> laravel::Result<()> {
    let world = world().await?;
    let grant = request(
        "employees.permission.grant",
        json!({ "employee_number": "E-001", "permission": "employees.view" }),
    );

    for risky in [add_role(), grant] {
        let outcome = issue(&world.operator, &world.tenant, &risky).await?;
        let refusal = outcome.err().expect("refused");

        assert_eq!(refusal, Refusal::NeedsApproval);
        assert_eq!(
            refusal.message(),
            "Operasi ini butuh persetujuan orang kedua. Ajukan permintaan persetujuan lebih dulu; operasi baru berjalan setelah disetujui."
        );
    }
    assert_eq!(rows().await?, 0);

    // An operation that only takes rights away goes through `issue` as before.
    assert!(issue(&world.operator, &world.tenant, &remove_role()).await?.is_ok());

    Ok(())
}

#[laravel::test]
async fn a_valid_approval_is_recorded_on_the_row_and_in_the_token(_app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let approver = member(SupportRole::Approver).await?;
    let request = agreed(&world, &approver).await?;
    let approval = Approval::of(&request).expect("an agreement");

    let issued = issue_with(&world.operator, &world.tenant, &add_role(), Some(approval))
        .await?
        .expect("issued");

    assert_eq!(issued.run.approval_id, Some(request.id));
    assert_eq!(issued.run.approver_id, Some(approver.id));
    assert_eq!(issued.run.risk, OperationRisk::High);
    assert_eq!(part(&issued.token, 1)["approval"], request.id);
    assert_eq!(part(&issued.token, 1)["approver"], approver.public_id.to_string());

    // An admin may give it too.
    let admin = member(SupportRole::Admin).await?;
    let by_admin = Approval::of(&agreed(&world, &admin).await?).expect("an agreement");
    assert!(
        issue_with(&world.operator, &world.tenant, &add_role(), Some(by_admin))
            .await?
            .is_ok()
    );

    Ok(())
}

#[laravel::test]
async fn the_approver_cannot_be_the_requester(_app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let approver = member(SupportRole::Approver).await?;
    let request = agreed(&world, &approver).await?;
    let own = altered(&request, |request| request.approver_id = Some(world.operator.id));

    let outcome = issue_with(&world.operator, &world.tenant, &add_role(), Some(own)).await?;

    assert_eq!(outcome.err(), Some(Refusal::ApproverIsRequester));
    assert_eq!(rows().await?, 0);

    // Even when the requester is an admin, who could approve someone else's.
    let admin = member(SupportRole::Admin).await?;
    let own = altered(&request, |request| request.approver_id = Some(admin.id));
    let outcome = issue_with(&admin, &world.tenant, &add_role(), Some(own)).await?;
    assert_eq!(outcome.err(), Some(Refusal::ApproverIsRequester));

    Ok(())
}

#[laravel::test]
async fn the_approver_must_be_an_approver_or_admin(_app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let operator = member(SupportRole::Operator).await?;
    let nobody = User::factory().with_two_factor(SECRET).create().await?;
    let no_second_step = User::factory().support(SupportRole::Approver).create().await?;
    let suspended = member(SupportRole::Approver).await?;
    update!(User::query().filter(User::id.eq(suspended.id)) { suspended_at: laravel::now() }).await?;

    let request = agreed(&world, &member(SupportRole::Approver).await?).await?;

    for (number, approver) in [&operator, &nobody, &no_second_step, &suspended]
        .into_iter()
        .enumerate()
    {
        let approval = altered(&request, |request| request.approver_id = Some(approver.id));
        let outcome = issue_with(&world.operator, &world.tenant, &add_role(), Some(approval)).await?;

        assert_eq!(outcome.err(), Some(Refusal::ApproverNotAllowed), "approver {number}");
    }

    // Nobody at all.
    let ghost = altered(&request, |request| request.approver_id = Some(999_999));
    let outcome = issue_with(&world.operator, &world.tenant, &add_role(), Some(ghost)).await?;
    assert_eq!(outcome.err(), Some(Refusal::ApproverNotAllowed));

    // Someone who agreed and then stopped being one is read again when the order is signed.
    let leaving = member(SupportRole::Approver).await?;
    let agreed_by_leaving = Approval::of(&agreed(&world, &leaving).await?).expect("an agreement");
    update!(User::query().filter(User::id.eq(leaving.id)) { suspended_at: laravel::now() }).await?;
    let outcome = issue_with(&world.operator, &world.tenant, &add_role(), Some(agreed_by_leaving)).await?;
    assert_eq!(outcome.err(), Some(Refusal::ApproverNotAllowed));
    assert_eq!(rows().await?, 0);

    Ok(())
}

#[laravel::test]
async fn an_approval_for_another_tenant_operation_or_params_is_refused(_app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let approver = member(SupportRole::Approver).await?;
    let other_tenant = tenant_named("maju-lain").await?;
    let request = agreed(&world, &approver).await?;
    let good = Approval::of(&request).expect("an agreement");

    let wrong = [
        altered(&request, |request| request.tenant_id = other_tenant.id),
        altered(&request, |request| {
            request.operation = "employees.permission.grant".to_owned()
        }),
        altered(&request, |request| {
            request.params_sha256 = params_sha256(&json!({ "employee_number": "E-002", "role": "hr_manager" }));
        }),
        altered(&request, |request| request.params_sha256 = "0".repeat(64)),
        altered(&request, |request| {
            request.params_sha256 = request.params_sha256.to_uppercase()
        }),
    ];
    for approval in wrong {
        let outcome = issue_with(&world.operator, &world.tenant, &add_role(), Some(approval)).await?;
        assert_eq!(outcome.err(), Some(Refusal::ApprovalMismatch));
    }
    assert_eq!(rows().await?, 0);

    // The same approval for the right thing works.
    assert!(
        issue_with(&world.operator, &world.tenant, &add_role(), Some(good))
            .await?
            .is_ok()
    );

    Ok(())
}

#[laravel::test]
async fn an_approval_backs_one_operation_only(_app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let approver = member(SupportRole::Approver).await?;
    let approval = Approval::of(&agreed(&world, &approver).await?).expect("an agreement");

    let first = issue_with(&world.operator, &world.tenant, &add_role(), Some(approval.clone())).await?;
    assert!(first.is_ok());
    let second = issue_with(&world.operator, &world.tenant, &add_role(), Some(approval.clone())).await?;

    assert_eq!(second.err(), Some(Refusal::ApprovalAlreadyUsed));
    assert_eq!(rows().await?, 1);

    // Not even another operator gets a second use of it.
    let other = member(SupportRole::Operator).await?;
    let third = issue_with(&other, &world.tenant, &add_role(), Some(approval)).await?;
    assert_eq!(third.err(), Some(Refusal::ApprovalAlreadyUsed));
    assert_eq!(rows().await?, 1);

    Ok(())
}

#[laravel::test]
async fn a_refused_issue_leaves_no_row(_app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let approver = member(SupportRole::Approver).await?;
    let mismatched = altered(&agreed(&world, &approver).await?, |request| {
        request.operation = "employees.role.remove".to_owned();
    });

    let _ = issue(&world.operator, &world.tenant, &add_role()).await?;
    let _ = issue_with(&world.operator, &world.tenant, &add_role(), None).await?;
    let _ = issue_with(&world.operator, &world.tenant, &add_role(), Some(mismatched)).await?;
    let _ = issue(
        &world.operator,
        &world.tenant,
        &request("employees.role.remove", json!({})),
    )
    .await;

    assert_eq!(rows().await?, 0);

    Ok(())
}

/// S4-F5: an agreement that no request holds is not one, however well it is made up.
#[laravel::test]
async fn an_approval_that_no_request_holds_is_refused(_app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let approver = member(SupportRole::Approver).await?;
    let request = agreed(&world, &approver).await?;
    let made_up = altered(&request, |request| request.id = 501);

    let outcome = issue_with(&world.operator, &world.tenant, &add_role(), Some(made_up)).await?;

    assert_eq!(outcome.err(), Some(Refusal::ApprovalNotGranted));
    assert_eq!(rows().await?, 0);

    Ok(())
}

/// S4-F5: only a request that was agreed to, and not used, gives an agreement.
#[laravel::test]
async fn an_approval_from_a_request_that_was_turned_down_or_taken_back_is_refused(
    _app: Application,
) -> laravel::Result<()> {
    let world = world().await?;
    let approver = member(SupportRole::Approver).await?;

    let rejected = operation_approvals::request(&world.operator, &world.tenant, &add_role())
        .await?
        .expect("asked");
    let rejected = operation_approvals::reject(rejected.id, &approver, "Tidak sesuai tiket")
        .await?
        .expect("rejected");
    let cancelled = operation_approvals::request(&world.operator, &world.tenant, &add_role())
        .await?
        .expect("asked");
    assert!(operation_approvals::cancel(cancelled.id, &world.operator).await?);
    let cancelled = SupportOperationApproval::find_or_fail(cancelled.id).await?;

    for request in [rejected, cancelled] {
        let outcome = issue_with(
            &world.operator,
            &world.tenant,
            &add_role(),
            Some(altered(&request, |request| {
                request.status = ApprovalStatus::Approved;
                request.approver_id = Some(approver.id);
            })),
        )
        .await?;

        assert_eq!(outcome.err(), Some(Refusal::ApprovalNotGranted), "{:?}", request.status);
    }
    assert_eq!(rows().await?, 0);

    Ok(())
}

/// S4-F7: the agreement itself knows when it ran out; the caller that checked the clock is not the
/// only one standing between an old agreement and a signature.
#[laravel::test]
async fn an_approval_that_ran_out_is_refused_by_the_order_itself(app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let approver = member(SupportRole::Approver).await?;
    let request = agreed(&world, &approver).await?;
    let held = Approval::of(&request).expect("an agreement");

    app.travel_to(request.expires_at);
    let outcome = issue_with(&world.operator, &world.tenant, &add_role(), Some(held.clone())).await?;

    assert_eq!(outcome.err(), Some(Refusal::ApprovalExpired));
    assert_eq!(rows().await?, 0);

    // The last second before it runs out, it still works.
    app.travel_to(request.expires_at.minus(1.second()));
    let outcome = issue_with(&world.operator, &world.tenant, &add_role(), Some(held)).await?;
    assert!(outcome.is_ok());

    Ok(())
}

/// S4-F7: the clock is the application's own, so it can run back; what the database says of the
/// request must not be undone by it.
#[laravel::test]
async fn an_approval_marked_expired_stays_refused_when_the_clock_runs_back(app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let approver = member(SupportRole::Approver).await?;
    let request = agreed(&world, &approver).await?;
    let held = Approval::of(&request).expect("an agreement");

    app.travel_to(request.expires_at);
    assert_eq!(expire_due().await?, 1);
    app.travel_to(request.expires_at.minus(10.minutes()));
    let outcome = issue_with(&world.operator, &world.tenant, &add_role(), Some(held)).await?;

    assert_eq!(outcome.err(), Some(Refusal::ApprovalNotGranted));
    assert_eq!(rows().await?, 0);

    Ok(())
}

/// Only a request that someone agreed to and nobody used gives an agreement at all.
#[laravel::test]
async fn only_a_request_that_was_agreed_to_and_not_used_gives_an_agreement(_app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let approver = member(SupportRole::Approver).await?;
    let add = add_role();
    let ask = || operation_approvals::request(&world.operator, &world.tenant, &add);

    let pending = ask().await?.expect("asked");
    assert!(Approval::of(&pending).is_none(), "pending");
    let rejected = ask().await?.expect("asked");
    let rejected = operation_approvals::reject(rejected.id, &approver, "Tidak sesuai tiket")
        .await?
        .expect("rejected");
    assert!(Approval::of(&rejected).is_none(), "rejected");
    let cancelled = ask().await?.expect("asked");
    assert!(operation_approvals::cancel(cancelled.id, &world.operator).await?);
    assert!(
        Approval::of(&SupportOperationApproval::find_or_fail(cancelled.id).await?).is_none(),
        "cancelled"
    );
    let agreed = agreed(&world, &approver).await?;
    assert!(Approval::of(&agreed).is_some(), "agreed");
    let mut used = agreed.clone();
    used.used_at = Some(laravel::now().timestamp());
    assert!(Approval::of(&used).is_none(), "used");
    used.used_at = None;
    used.status = ApprovalStatus::Used;
    assert!(Approval::of(&used).is_none(), "used");

    Ok(())
}
