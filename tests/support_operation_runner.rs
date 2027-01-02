//! The call the platform makes to a tenant's application once an order is signed: where it goes,
//! what it carries, how each answer is kept, and who is told. An answer that never came is not
//! tried again.

use app::actions::oauth;
use app::mail::{SupportAlert, SupportChangeNotice};
use app::models::{
    ApplicationStatus, AuditEvent, Membership, MembershipStatus, OauthClient, OperationStatus, Role, SupportOperation,
    SupportOperationApproval, SupportRole, Tenant, TenantApplication, TenantStatus, User,
};
use app::tenancy::support::operation_approvals::{self, carry_out};
use app::tenancy::support::operation_catalog::params_sha256;
use app::tenancy::support::operation_runner::run;
use app::tenancy::support::operation_token::{OperationRequest, Refusal};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use laravel::http::client::{self, HttpFake, Request};
use laravel::mail;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

const SECRET: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
const ADDRESS: &str = "http://localhost:4001";
const EVENTS: &str = "http://localhost:4001/api/sso-sas/events";
const REMOVE: &str = "http://localhost:4001/api/v1/hrms/support/operations/employees.role.remove";

async fn member(role: SupportRole) -> laravel::Result<User> {
    let user = User::factory().with_two_factor(SECRET).support(role).create().await?;

    User::find_or_fail(user.id).await
}

async fn hrms_at(events: &str) -> laravel::Result<OauthClient> {
    let (client, _) =
        oauth::register_client("HRMS", &["http://localhost:4001/callback".to_owned()], None, true).await?;
    let client = oauth::link_to_application(client, "hrms", None).await?;

    oauth::set_notification_uris(client, None, Some(events)).await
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

async fn owner_of(tenant: &Tenant) -> laravel::Result<User> {
    let owner = User::factory().create().await?;
    create!(Membership {
        tenant_id: tenant.id,
        user_id: Some(owner.id),
        email: owner.email.clone(),
        role: Role::Owner,
        status: MembershipStatus::Active,
    })
    .await?;

    Ok(owner)
}

struct World {
    tenant: Tenant,
    operator: User,
    owner: User,
    admin: User,
}

async fn world() -> laravel::Result<World> {
    hrms_at(EVENTS).await?;
    let tenant = tenant_named("maju-jaya").await?;

    Ok(World {
        owner: owner_of(&tenant).await?,
        operator: member(SupportRole::Operator).await?,
        admin: member(SupportRole::Admin).await?,
        tenant,
    })
}

fn request(operation: &str, params: Value) -> OperationRequest {
    OperationRequest {
        operation: operation.to_owned(),
        ticket: "TKT-600".to_owned(),
        reason: "Karyawan pindah divisi dan tidak lagi mengelola cuti".to_owned(),
        params,
    }
}

fn remove() -> OperationRequest {
    request(
        "employees.role.remove",
        json!({ "employee_number": "E-001", "role": "hr_officer" }),
    )
}

/// What HRMS answers when it did the thing, naming the operation it was asked for.
fn ok() -> impl Fn(&Request) -> client::FakeResponse + Send + Sync + 'static {
    |sent: &Request| {
        let operation = sent.url().rsplit('/').next().unwrap_or_default().to_owned();

        client::response().json(json!({
            "data": { "operation": operation, "changed": true, "summary": "Peran dicabut." },
            "correlation_id": "sup-1",
        }))
    }
}

fn said(status: u16, code: &str, message: &str) -> client::FakeResponse {
    client::response()
        .status(status)
        .json(json!({ "error": { "code": code, "message": message }, "correlation_id": "sup-1" }))
}

fn fake(response: impl Into<client::FakeHandler>) -> HttpFake {
    client::fake().with("localhost:4001/api/v1/hrms/support/operations/*", response)
}

fn bearer(request: &Request) -> String {
    request
        .header("authorization")
        .and_then(|value| value.strip_prefix("Bearer "))
        .unwrap_or_default()
        .to_owned()
}

fn claims_of(token: &str) -> Value {
    let bytes = URL_SAFE_NO_PAD.decode(token.split('.').nth(1).unwrap()).unwrap();

    serde_json::from_slice(&bytes).unwrap()
}

async fn count_of(action: &str) -> laravel::Result<u64> {
    AuditEvent::query().filter(AuditEvent::action.eq(action)).count().await
}

/// A request for `employees.role.add` that the world's operator made and a second person agreed to.
async fn approved_add(world: &World) -> laravel::Result<SupportOperationApproval> {
    let approver = member(SupportRole::Approver).await?;
    let asked = operation_approvals::request(
        &world.operator,
        &world.tenant,
        &request(
            "employees.role.add",
            json!({ "employee_number": "E-001", "role": "hr_manager" }),
        ),
    )
    .await?
    .expect("asked");

    Ok(operation_approvals::approve(asked.id, &approver, &asked.params_sha256)
        .await?
        .expect("agreed"))
}

#[laravel::test]
async fn a_success_is_logged_and_the_owners_are_told(_app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let _http = fake(ok());
    let mail = mail::fake();

    let run = run(&world.operator, &world.tenant, &remove()).await?.expect("ran");

    assert_eq!(run.status, OperationStatus::Succeeded);
    assert_eq!(run.http_status, Some(200));
    assert_eq!(run.outcome_code.as_deref(), Some("ok"));
    assert_eq!(run.outcome_message.as_deref(), Some("Peran dicabut."));
    assert!(run.finished_at.is_some());
    let stored = SupportOperation::find_or_fail(run.id).await?;
    assert_eq!(stored.status, OperationStatus::Succeeded);

    let told = mail.queued::<SupportChangeNotice>();
    assert_eq!(told.len(), 1);
    assert!(told[0].has_to(&world.owner.email));
    let notice = told[0].mailable();
    assert_eq!(notice.ticket, "TKT-600");
    assert!(notice.what.contains("Cabut peran karyawan"), "{}", notice.what);
    assert!(
        notice.what.contains("Karyawan pindah divisi"),
        "the reason is told: {}",
        notice.what
    );
    mail.assert_not_sent::<SupportAlert>();

    Ok(())
}

#[laravel::test]
async fn a_refusal_from_hrms_is_logged_with_its_code_and_nobody_is_told(_app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let long = "x".repeat(400);
    let _http = fake(said(404, "employee_not_found", &long));
    let mail = mail::fake();

    let run = run(&world.operator, &world.tenant, &remove()).await?.expect("ran");

    assert_eq!(run.status, OperationStatus::Refused);
    assert_eq!(run.http_status, Some(404));
    assert_eq!(run.outcome_code.as_deref(), Some("employee_not_found"));
    assert_eq!(run.outcome_message.as_deref().map(str::len), Some(255));
    mail.assert_not_sent::<SupportChangeNotice>();
    mail.assert_not_sent::<SupportAlert>();

    Ok(())
}

#[laravel::test]
async fn a_server_error_is_logged_as_failed(_app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let mail = mail::fake();

    for (status, code) in [(500, "internal"), (503, "tenant_not_ready"), (429, "rate_limited")] {
        let _http = fake(said(status, code, "tidak bisa"));
        let done = run(&world.operator, &world.tenant, &remove()).await?.expect("ran");

        assert_eq!(done.status, OperationStatus::Failed, "{status}");
        assert_eq!(done.http_status, Some(i32::from(status)));
        assert_eq!(done.outcome_code.as_deref(), Some(code));
    }

    // A 500 that is not the application's shape still says what it was.
    let _http = fake(client::response().status(500).body("<html>oops</html>"));
    let done = run(&world.operator, &world.tenant, &remove()).await?.expect("ran");
    assert_eq!(done.status, OperationStatus::Failed);
    assert_eq!(done.http_status, Some(500));
    assert!(done.outcome_code.is_some());
    mail.assert_not_sent::<SupportChangeNotice>();

    // A redirect is not followed, and is not a success.
    let _http = fake(
        client::response()
            .status(302)
            .header("location", "http://evil.example.test/"),
    );
    let done = run(&world.operator, &world.tenant, &remove()).await?.expect("ran");
    assert_eq!(done.status, OperationStatus::Failed);
    assert_eq!(done.http_status, Some(302));

    Ok(())
}

/// A proxy that gives up says nothing of whether the application had already done the thing, so
/// it is not written down as a failure that may be tried again.
#[laravel::test]
async fn a_gateway_answer_that_is_not_from_hrms_is_unknown_and_nobody_is_told_it_was_done(
    _app: Application,
) -> laravel::Result<()> {
    let world = world().await?;
    let mail = mail::fake();

    for status in [502, 503, 504] {
        let _http = fake(client::response().status(status).body("<html>bad gateway</html>"));
        let done = run(&world.operator, &world.tenant, &remove()).await?.expect("ran");

        assert_eq!(done.status, OperationStatus::Unknown, "{status}");
        assert_eq!(done.http_status, Some(i32::from(status)));
        assert!(
            done.outcome_message
                .as_deref()
                .is_some_and(|message| message.contains("periksa")),
            "{status}: {:?}",
            done.outcome_message
        );
    }
    mail.assert_not_sent::<SupportChangeNotice>();
    mail.assert_not_sent::<SupportAlert>();

    Ok(())
}

#[laravel::test]
async fn a_200_that_is_not_the_answer_of_hrms_to_this_order_is_unknown(_app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let mail = mail::fake();

    for body in [
        client::response().body("<html>selamat datang</html>"),
        client::response().json(json!({})),
        client::response().json(json!({ "data": { "operation": "employees.role.remove" } })),
        client::response().json(json!({ "data": { "operation": "employees.role.remove", "summary": 7 } })),
        client::response().json(json!({ "data": { "operation": "employees.role.add", "summary": "Peran dicabut." } })),
        client::response().json(json!({ "data": { "summary": "Peran dicabut." } })),
    ] {
        let _http = fake(body);
        let done = run(&world.operator, &world.tenant, &remove()).await?.expect("ran");

        assert_eq!(done.status, OperationStatus::Unknown);
        assert_eq!(done.http_status, Some(200));
        assert!(
            done.outcome_message
                .as_deref()
                .is_some_and(|message| message.contains("periksa")),
            "{:?}",
            done.outcome_message
        );
    }
    mail.assert_not_sent::<SupportChangeNotice>();

    Ok(())
}

#[laravel::test]
async fn a_timeout_is_logged_as_unknown_and_is_not_retried(_app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let http = fake(client::failed_connection());
    let mail = mail::fake();

    let run = run(&world.operator, &world.tenant, &remove()).await?.expect("ran");

    assert_eq!(run.status, OperationStatus::Unknown);
    assert_eq!(run.http_status, None);
    assert_eq!(run.outcome_code.as_deref(), Some("tanpa_jawaban"));
    assert!(
        run.outcome_message
            .as_deref()
            .is_some_and(|message| message.contains("periksa"))
    );
    http.assert_sent_count(1);
    mail.assert_not_sent::<SupportChangeNotice>();

    Ok(())
}

#[laravel::test]
async fn the_call_goes_to_the_hrms_client_address_with_the_token_the_correlation_id_and_only_the_typed_params(
    _app: Application,
) -> laravel::Result<()> {
    let world = world().await?;
    let http = fake(ok());

    let run = run(&world.operator, &world.tenant, &remove()).await?.expect("ran");

    let [(sent, _)] = http.recorded().try_into().unwrap_or_else(|_| panic!("one call"));
    assert_eq!(sent.url(), REMOVE);
    assert_eq!(sent.method(), laravel::http::Method::POST);
    assert_eq!(
        sent.header("x-correlation-id"),
        Some(format!("sup-{}", run.id).as_str())
    );
    let token = bearer(&sent);
    let claims = claims_of(&token);
    assert_eq!(claims["run"], run.id);
    assert_eq!(claims["jti"], run.jti);
    assert_eq!(claims["operation"], "employees.role.remove");
    assert_eq!(claims["tenant"], world.tenant.public_id.to_string());
    assert_eq!(
        sent.data(),
        json!({
            "tenant": world.tenant.public_id.to_string(),
            "params": { "employee_number": "E-001", "role": "hr_officer" },
        })
    );

    Ok(())
}

#[laravel::test]
async fn the_token_appears_in_no_row_log_or_error_message(_app: Application) -> laravel::Result<()> {
    let world = world().await?;
    // An application that answers with what it was sent.
    let _http = client::fake().with("localhost:4001/*", |sent: &Request| {
        let token = bearer(sent);

        client::response()
            .status(422)
            .json(json!({ "error": { "code": "params_invalid", "message": format!("kembali: {token}") } }))
    });
    let mail = mail::fake();

    let run = run(&world.operator, &world.tenant, &remove()).await?.expect("ran");

    let kept = serde_json::to_string(&SupportOperation::find_or_fail(run.id).await?).unwrap();
    assert!(kept.contains("params_invalid"));
    assert!(!kept.contains("eyJ"), "a token is in the row: {kept}");
    assert!(
        run.outcome_message
            .as_deref()
            .is_some_and(|message| !message.contains("eyJ"))
    );
    for event in AuditEvent::query().get().await? {
        assert!(!serde_json::to_string(&event).unwrap().contains("eyJ"));
    }
    for sent in mail.queued::<SupportAlert>() {
        assert!(!sent.mailable().detail.contains("eyJ"));
    }

    Ok(())
}

/// Everything the application reported while the tests of this file ran, as text.
static REPORTED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

fn app_that_keeps_its_reports() -> Application {
    app::testing::configure()
        .with_errors(|errors, _| {
            errors.report_all(|error| {
                let text = format!("{error} | {error:?} | {:?}", error.chain().collect::<Vec<_>>());
                REPORTED.lock().unwrap().push(text);
            });
        })
        .create()
}

/// What the platform holds that the application it calls must never be handed back: the token it
/// was sent, and the key that signs tokens.
async fn assert_nothing_of_the_order_is_kept(
    run: &SupportOperation,
    token: &str,
    mail: &mail::MailFake,
) -> laravel::Result<()> {
    let mut seen = serde_json::to_string(&SupportOperation::find_or_fail(run.id).await?).unwrap();
    for event in AuditEvent::query().get().await? {
        seen.push_str(&serde_json::to_string(&event).unwrap());
    }
    for sent in mail.queued::<SupportAlert>() {
        seen.push_str(&sent.mailable().detail);
    }
    for sent in mail.queued::<SupportChangeNotice>() {
        let notice = sent.mailable();
        seen.push_str(&format!(
            "{} {} {:?} {}",
            notice.what, notice.ticket, notice.table, notice.operator
        ));
    }
    seen.push_str(&REPORTED.lock().unwrap().join("\n"));

    assert!(!token.is_empty());
    let signature = token.rsplit('.').next().unwrap();
    for secret in [token, signature, "eyJ", "PRIVATE KEY"] {
        assert!(
            !seen.contains(secret),
            "`{secret}` is in what the platform keeps:\n{seen}"
        );
    }

    Ok(())
}

static SENT: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

#[laravel::test(app = app_that_keeps_its_reports)]
async fn a_call_that_fails_on_the_wire_reports_and_keeps_nothing_of_the_token(
    _app: Application,
) -> laravel::Result<()> {
    REPORTED.lock().unwrap().clear();
    let world = world().await?;
    // The application sees the order, and then the line goes dead.
    let _http = fake(|sent: &Request| {
        *SENT.lock().unwrap() = bearer(sent);

        client::failed_connection()
    });
    let mail = mail::fake();

    let run = run(&world.operator, &world.tenant, &remove()).await?.expect("ran");

    assert_eq!(run.status, OperationStatus::Unknown);
    assert!(
        !REPORTED.lock().unwrap().is_empty(),
        "the failed call was not reported at all"
    );
    let token = SENT.lock().unwrap().clone();
    assert_nothing_of_the_order_is_kept(&run, &token, &mail).await
}

/// S4-F2: the code an application answers with goes into a column of 64 characters. One longer than
/// that must not fail the update that ends the row after the call was made and leave it `issued`.
#[laravel::test]
async fn an_answer_with_a_code_longer_than_the_column_still_ends_the_row(_app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let _http = fake(said(500, &"x".repeat(200), "gagal"));

    let run = run(&world.operator, &world.tenant, &remove()).await?.expect("ran");

    assert_eq!(run.status, OperationStatus::Failed);
    let kept = SupportOperation::find_or_fail(run.id).await?;
    assert_eq!(kept.status, OperationStatus::Failed, "the row is left as it was signed");
    assert_eq!(
        kept.outcome_code,
        Some("x".repeat(64)),
        "the code is cut to the column, not dropped"
    );
    assert_eq!(
        run.outcome_code, kept.outcome_code,
        "the caller is told what the row keeps"
    );
    assert!(kept.finished_at.is_some());

    Ok(())
}

/// The cut is in characters: 64 bytes would split a letter of two or four bytes, and the database
/// counts characters, so fewer than 64 would lose more than it must.
#[laravel::test]
async fn a_long_code_is_cut_by_characters_and_never_inside_one(_app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let code = format!("{}{}", "é".repeat(63), "\u{1F600}".repeat(40));
    let _http = fake(said(422, &code, "gagal"));

    let run = run(&world.operator, &world.tenant, &remove()).await?.expect("ran");

    let kept = SupportOperation::find_or_fail(run.id).await?;
    assert_eq!(kept.status, OperationStatus::Refused);
    assert_eq!(kept.outcome_code, Some(format!("{}\u{1F600}", "é".repeat(63))));

    Ok(())
}

/// A code of exactly 64 characters is kept whole.
#[laravel::test]
async fn a_code_that_fits_the_column_is_kept_whole(_app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let code = "k".repeat(64);
    let _http = fake(said(500, &code, "gagal"));

    let run = run(&world.operator, &world.tenant, &remove()).await?.expect("ran");

    assert_eq!(SupportOperation::find_or_fail(run.id).await?.outcome_code, Some(code));

    Ok(())
}

#[laravel::test]
async fn another_tenants_address_or_public_id_is_never_used(_app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let other = tenant_named("sentosa").await?;
    // Another application's client, with an address of its own, which is not HRMS's.
    let (payroll, _) =
        oauth::register_client("Lain", &["http://localhost:4002/callback".to_owned()], None, true).await?;
    oauth::set_notification_uris(payroll, None, Some("http://localhost:4002/api/sso-sas/events")).await?;
    let http = client::fake().with("localhost/*", ok());
    let http = http.with("localhost:4001/*", ok());

    run(&world.operator, &other, &remove()).await?.expect("ran");

    http.assert_sent_count(1);
    http.assert_sent(|sent| sent.url().starts_with(ADDRESS) && sent.data()["tenant"] == other.public_id.to_string());
    http.assert_not_sent(|sent| {
        sent.url().contains("4002") || sent.data()["tenant"] == world.tenant.public_id.to_string()
    });

    Ok(())
}

#[laravel::test]
async fn a_high_risk_success_alerts_every_support_admin(app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let second_admin = member(SupportRole::Admin).await?;
    let outsider = member(SupportRole::Operator).await?;
    let _http = fake(ok());
    let mail = mail::fake();

    let agreed = approved_add(&world).await?;
    let run = carry_out(agreed.id, &world.operator).await?.expect("ran");

    assert_eq!(run.status, OperationStatus::Succeeded);
    let alerts = mail.queued::<SupportAlert>();
    assert!(alerts.iter().any(|alert| alert.has_to(&world.admin.email)));
    assert!(alerts.iter().any(|alert| alert.has_to(&second_admin.email)));
    assert!(!alerts.iter().any(|alert| alert.has_to(&outsider.email)));
    let detail = &alerts[0].mailable().detail;
    assert!(
        detail.contains("TKT-600") && detail.contains(&world.operator.name),
        "{detail}"
    );
    assert_eq!(count_of("support_high_risk_operation").await?, 1);

    // Once an hour for one person on one tenant.
    let agreed = approved_add(&world).await?;
    carry_out(agreed.id, &world.operator).await?.expect("ran");
    assert_eq!(count_of("support_high_risk_operation").await?, 1);
    app.travel(61.minutes());
    let agreed = approved_add(&world).await?;
    carry_out(agreed.id, &world.operator).await?.expect("ran");
    assert_eq!(count_of("support_high_risk_operation").await?, 2);

    Ok(())
}

#[laravel::test]
async fn more_than_three_runs_in_a_day_by_one_operator_on_one_tenant_alerts(app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let other_tenant = tenant_named("sentosa").await?;
    let someone = member(SupportRole::Operator).await?;
    let _http = fake(ok());
    let mail = mail::fake();

    for _ in 0..3 {
        run(&world.operator, &world.tenant, &remove()).await?.expect("ran");
    }
    // Neither another tenant nor another person counts.
    run(&world.operator, &other_tenant, &remove()).await?.expect("ran");
    run(&someone, &world.tenant, &remove()).await?.expect("ran");
    assert_eq!(count_of("support_many_operations").await?, 0);
    mail.assert_not_sent::<SupportAlert>();

    run(&world.operator, &world.tenant, &remove()).await?.expect("ran");

    assert_eq!(count_of("support_many_operations").await?, 1);
    mail.assert_queued_where::<SupportAlert>(|alert| alert.has_to(&world.admin.email));

    // A day later the count starts again.
    app.travel(25.hours());
    for _ in 0..3 {
        run(&world.operator, &world.tenant, &remove()).await?.expect("ran");
    }
    assert_eq!(count_of("support_many_operations").await?, 1);

    Ok(())
}

#[laravel::test]
async fn repeated_refusals_alert(app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let mail = mail::fake();

    let _http = fake(said(404, "employee_not_found", "tidak ada"));
    for _ in 0..2 {
        run(&world.operator, &world.tenant, &remove()).await?.expect("ran");
    }
    assert_eq!(count_of("support_repeated_operation_refusals").await?, 0);
    mail.assert_not_sent::<SupportAlert>();

    // A server error counts with them.
    let _http = fake(said(500, "internal", "rusak"));
    run(&world.operator, &world.tenant, &remove()).await?.expect("ran");
    assert_eq!(count_of("support_repeated_operation_refusals").await?, 1);
    mail.assert_queued_where::<SupportAlert>(|alert| alert.has_to(&world.admin.email));

    // And an hour later they are counted afresh, but an hour after the alert it may come again.
    app.travel(61.minutes());
    for _ in 0..3 {
        run(&world.operator, &world.tenant, &remove()).await?.expect("ran");
    }
    assert_eq!(count_of("support_repeated_operation_refusals").await?, 2);

    Ok(())
}

#[laravel::test]
async fn an_alert_is_sent_once_an_hour(_app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let _http = fake(said(404, "employee_not_found", "tidak ada"));
    let mail = mail::fake();

    for _ in 0..8 {
        run(&world.operator, &world.tenant, &remove()).await?.expect("ran");
    }

    assert_eq!(count_of("support_repeated_operation_refusals").await?, 1);
    let about_refusals = mail
        .queued::<SupportAlert>()
        .iter()
        .filter(|alert| alert.mailable().headline.contains("ditolak"))
        .count();
    assert_eq!(about_refusals, 1, "one admin, one alert for the hour");

    Ok(())
}

#[laravel::test]
async fn a_refused_issue_calls_nothing(_app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let http = fake(ok());
    let mail = mail::fake();

    // Needs a second person, and the agreement is not in hand.
    let risky = request(
        "employees.role.add",
        json!({ "employee_number": "E-001", "role": "hr_manager" }),
    );
    let outcome = run(&world.operator, &world.tenant, &risky).await?;
    assert_eq!(outcome.err(), Some(Refusal::NeedsApproval));

    // A typing mistake, and someone with no role.
    assert!(
        run(
            &world.operator,
            &world.tenant,
            &request("employees.role.remove", json!({}))
        )
        .await
        .is_err()
    );
    let nobody = User::factory().with_two_factor(SECRET).create().await?;
    assert!(run(&nobody, &world.tenant, &remove()).await.is_err());

    http.assert_nothing_sent();
    assert_eq!(SupportOperation::query().count().await?, 0);
    mail.assert_not_sent::<SupportChangeNotice>();
    mail.assert_not_sent::<SupportAlert>();

    Ok(())
}

#[laravel::test]
async fn role_add_and_permission_grant_succeed_only_with_a_valid_approval_and_are_fully_recorded(
    _app: Application,
) -> laravel::Result<()> {
    let world = world().await?;
    let approver = member(SupportRole::Approver).await?;
    let mail = mail::fake();
    let http = fake(ok());
    let grant = request(
        "employees.permission.grant",
        json!({ "employee_number": "E-001", "permission": "employees.view" }),
    );

    for (operation, asked) in [
        (
            "employees.role.add",
            request(
                "employees.role.add",
                json!({ "employee_number": "E-001", "role": "hr_manager" }),
            ),
        ),
        ("employees.permission.grant", grant),
    ] {
        // Without the agreement nothing is signed and nothing is called.
        let before = http.recorded().len();
        let outcome = run(&world.operator, &world.tenant, &asked).await?;
        assert_eq!(outcome.err(), Some(Refusal::NeedsApproval));
        assert_eq!(http.recorded().len(), before);

        let agreed = operation_approvals::request(&world.operator, &world.tenant, &asked)
            .await?
            .expect("requested");
        let agreed = operation_approvals::approve(agreed.id, &approver, &agreed.params_sha256)
            .await?
            .expect("approved");
        let run = carry_out(agreed.id, &world.operator).await?.expect("ran");

        assert_eq!(run.status, OperationStatus::Succeeded, "{operation}");
        assert_eq!(run.approval_id, Some(agreed.id));
        assert_eq!(run.approver_id, Some(approver.id));
        assert_eq!(run.operation, operation);
        assert_eq!(run.tenant_id, world.tenant.id);
        let recorded = http.recorded();
        let (sent, _) = recorded.last().expect("a call");
        assert_eq!(
            sent.url(),
            format!("{ADDRESS}/api/v1/hrms/support/operations/{operation}")
        );
        assert_eq!(
            sent.header("x-correlation-id"),
            Some(format!("sup-{}", run.id).as_str())
        );
        assert_eq!(
            sent.data(),
            json!({ "tenant": world.tenant.public_id.to_string(), "params": asked.params })
        );
        let claims = claims_of(&bearer(sent));
        assert_eq!(claims["approval"], agreed.id);
        assert_eq!(claims["approver"], approver.public_id.to_string());
        assert_eq!(claims["run"], run.id);
        assert_eq!(claims["params_sha256"], params_sha256(&asked.params));
    }

    assert_eq!(
        count_of("support_high_risk_operation").await?,
        1,
        "once an hour for one person"
    );
    let told = mail.queued::<SupportChangeNotice>();
    assert_eq!(told.len(), 2, "the owner is told of each");
    assert!(told.iter().all(|notice| notice.has_to(&world.owner.email)));

    Ok(())
}

#[laravel::test]
async fn every_operation_that_takes_rights_away_still_runs_without_approval(_app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let _http = fake(ok());

    for asked in [
        request(
            "employees.role.remove",
            json!({ "employee_number": "E-001", "role": "hr_officer" }),
        ),
        request(
            "employees.permission.revoke",
            json!({ "employee_number": "E-001", "permission": "employees.view" }),
        ),
        request("employees.access.revoke", json!({ "employee_number": "E-001" })),
    ] {
        let run = run(&world.operator, &world.tenant, &asked).await?.expect("ran");

        assert_eq!(run.status, OperationStatus::Succeeded, "{}", asked.operation);
        assert_eq!(run.approval_id, None);
        assert_eq!(run.approver_id, None);
    }
    assert_eq!(app::models::SupportOperationApproval::query().count().await?, 0);

    Ok(())
}
