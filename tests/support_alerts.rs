//! Who is told what, when support staff change a tenant's data or open it: the support admins, who
//! watch for what looks wrong, and the tenant's owner, who is told and not asked. What is said
//! names the tenant, the table, how many rows, the ticket and the person, and never a value.

use app::actions::tenants;
use app::mail::{SupportAlert, SupportChangeNotice};
use app::models::{
    ApplicationStatus, AuditEvent, ChangeStatus, Membership, MembershipStatus, Role, SupportMode,
    SupportOperationApproval, SupportRole, SupportSession, Tenant, TenantApplication, TenantStatus, User,
};
use app::tenancy::migrator::TenantMigrations;
use app::tenancy::support::operation_approvals;
use app::tenancy::support::operation_token::OperationRequest;
use app::tenancy::support::{changes, session};
use app::tenancy::{self};
use laravel::config::mail::MailerConfig;
use laravel::db::AnyConnection;
use laravel::db::sqlx::AssertSqlSafe;
use laravel::mail::{self, Email, SentMessage, Transport};
use laravel::testing::prelude::*;
use laravel::time::civil;

fn app_with_hrms() -> Application {
    app::testing::configure()
        .with_services(|app| {
            app.instance(TenantMigrations::bundled());
        })
        .create()
}

/// A transport that cannot deliver anything.
struct Broken;

impl Transport for Broken {
    async fn send(&self, _email: &Email) -> laravel::Result<SentMessage> {
        Err(laravel::Error::msg("the mail server is down"))
    }
}

/// The same application, with every mail failing.
fn app_with_broken_mail() -> Application {
    app::testing::configure()
        .with_env("MAIL_MAILER", "rusak")
        .with_config(|config, _| {
            config.mail.add_mailer("rusak", MailerConfig::custom("rusak"));
        })
        .with_services(|app| {
            app.instance(TenantMigrations::bundled());
            app.mail().extend("rusak", async |_app, _mailer| Ok(Broken));
        })
        .create()
}

async fn tenant_with_hrms(slug: &str) -> laravel::Result<Tenant> {
    let owner = User::factory().create().await?;
    let tenant = tenants::create(&owner, slug, slug).await?;
    tenants::activate(&tenant, "hrms").await?;

    Tenant::find_or_fail(tenant.id).await
}

async fn member(role: SupportRole) -> laravel::Result<User> {
    let user = User::factory()
        .with_two_factor("GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ")
        .support(role)
        .create()
        .await?;

    User::find_or_fail(user.id).await
}

fn inside(tenant: &Tenant) -> laravel::Result<AnyConnection> {
    tenancy::admin(Some(tenant.database_name.as_deref().unwrap()))
}

async fn run(tenant: &Tenant, sql: impl Into<String>) -> laravel::Result<()> {
    inside(tenant)?.query(AssertSqlSafe(sql.into())).unprepared().await?;

    Ok(())
}

async fn positions(tenant: &Tenant, count: u32) -> laravel::Result<()> {
    run(
        tenant,
        format!(
            "INSERT INTO hrms.positions (tenant_id, code, title, level, created_at, updated_at)
             SELECT 1, 'P' || n, 'Jabatan-Rahasia-' || n, 1, '2026-01-01', '2026-01-01' FROM generate_series(1, {count}) AS n"
        ),
    )
    .await
}

async fn open(operator: &User, tenant: &Tenant, mode: SupportMode) -> laravel::Result<SupportSession> {
    session::open(
        operator,
        tenant,
        "TKT-300",
        "Memperbaiki jabatan yang salah ketik di banyak baris",
        mode,
    )
    .await
}

/// The day of January 2040 (the 1st is a Sunday, the 3rd a Tuesday, the 7th a Saturday) and the hour
/// in Jakarta; far enough ahead to be after the clock of the test database for good.
fn jakarta(day: i8, hour: i8) -> laravel::time::Timestamp {
    jakarta_at(day, hour, 0)
}

fn jakarta_at(day: i8, hour: i8, minute: i8) -> laravel::time::Timestamp {
    civil::date(2040, 1, day)
        .at(hour, minute, 0, 0)
        .in_tz("Asia/Jakarta")
        .unwrap()
        .timestamp()
}

/// Whether a session opened at this time in Jakarta is told as one outside the hours support is
/// asked for. Each is by a person of its own, so that no other alert mixes in.
async fn is_off_hours(app: &Application, tenant: &Tenant, day: i8, hour: i8, minute: i8) -> laravel::Result<bool> {
    app.travel_to(jakarta_at(day, hour, minute));
    let before = count_of("support_off_hours").await?;
    open(&member(SupportRole::Operator).await?, tenant, SupportMode::Ro).await?;

    Ok(count_of("support_off_hours").await? > before)
}

async fn count_of(action: &str) -> laravel::Result<u64> {
    AuditEvent::query().filter(AuditEvent::action.eq(action)).count().await
}

/// Proposes and approves a change of `rows` positions, and returns once it has been carried out.
async fn commit(tenant: &Tenant, proposer: &User, approver: &User, rows: u32) -> laravel::Result<()> {
    let session = open(proposer, tenant, SupportMode::Ro).await?;
    let request = changes::propose(
        &session,
        proposer,
        &format!("UPDATE hrms.positions SET quota = 9 WHERE level = 1 AND id <= {rows}"),
    )
    .await?;
    assert_eq!(request.status, ChangeStatus::Previewed, "{:?}", request.failure);
    let hash = request.preview_hash.clone().unwrap();
    changes::approve(request.id, approver, &hash).await?.expect("approved");

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn a_commit_of_more_than_100_rows_alerts_support_admins(app: Application) -> laravel::Result<()> {
    // Inside the hours support is asked for, whatever the clock of the machine says.
    app.travel_to(jakarta(3, 10));
    let tenant = tenant_with_hrms("maju-jaya").await?;
    positions(&tenant, 101).await?;
    let (operator, approver) = (
        member(SupportRole::Operator).await?,
        member(SupportRole::Approver).await?,
    );
    let admin = member(SupportRole::Admin).await?;
    let outsider = member(SupportRole::Operator).await?;
    let mail = mail::fake();

    commit(&tenant, &operator, &approver, 100).await?;
    mail.assert_not_sent::<SupportAlert>();
    assert_eq!(
        count_of("support_large_change").await?,
        0,
        "a hundred is still ordinary"
    );

    commit(&tenant, &operator, &approver, 101).await?;
    mail.assert_queued_where::<SupportAlert>(|alert| alert.has_to(&admin.email));
    assert!(
        !mail
            .queued::<SupportAlert>()
            .iter()
            .any(|alert| alert.has_to(&outsider.email))
    );
    assert_eq!(count_of("support_large_change").await?, 1);
    let sent = mail.queued::<SupportAlert>();
    let detail = &sent[0].mailable().detail;
    assert!(
        detail.contains("101") && detail.contains("positions") && detail.contains("TKT-300"),
        "{detail}"
    );
    assert!(!detail.contains("Rahasia"), "{detail}");

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn an_off_hours_session_alerts(app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    let operator = member(SupportRole::Operator).await?;
    let admin = member(SupportRole::Admin).await?;
    let mail = mail::fake();

    // Tuesday 10:00 in Jakarta is the working day; the rest is not.
    app.travel_to(jakarta(3, 10));
    open(&operator, &tenant, SupportMode::Ro).await?;
    mail.assert_not_sent::<SupportAlert>();
    app.travel_to(jakarta(3, 18));
    open(&member(SupportRole::Operator).await?, &tenant, SupportMode::Ro).await?;
    mail.assert_not_sent::<SupportAlert>();

    for (day, hour) in [(3, 6), (3, 19), (7, 10), (1, 10)] {
        let before = mail.queued::<SupportAlert>().len();
        app.travel_to(jakarta(day, hour));
        open(&member(SupportRole::Operator).await?, &tenant, SupportMode::Ro).await?;
        assert_eq!(mail.queued::<SupportAlert>().len(), before + 1, "day {day}, {hour}:00");
    }
    mail.assert_queued_where::<SupportAlert>(|alert| alert.has_to(&admin.email));
    assert!(count_of("support_off_hours").await? >= 4);

    // More than three sessions of one person on one tenant in a day is its own alert.
    let busy = member(SupportRole::Operator).await?;
    app.travel_to(jakarta(3, 11));
    let before = count_of("support_many_sessions").await?;
    for _ in 0..3 {
        open(&busy, &tenant, SupportMode::Ro).await?;
    }
    assert_eq!(count_of("support_many_sessions").await?, before);
    open(&busy, &tenant, SupportMode::Ro).await?;
    assert_eq!(count_of("support_many_sessions").await?, before + 1);

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn repeated_refusals_alert_once_per_window(app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    let operator = member(SupportRole::Operator).await?;
    member(SupportRole::Admin).await?;
    let mail = mail::fake();
    app.travel_to(jakarta(3, 10));
    let session = open(&operator, &tenant, SupportMode::Ro).await?;
    let refuse = async |times: usize| {
        for _ in 0..times {
            let _ = changes::propose(&session, &operator, "DROP TABLE hrms.employees").await;
        }
    };

    refuse(4).await;
    assert_eq!(count_of("support_repeated_refusals").await?, 0);
    refuse(1).await;
    assert_eq!(count_of("support_repeated_refusals").await?, 1);
    refuse(6).await;
    assert_eq!(
        count_of("support_repeated_refusals").await?,
        1,
        "once for the window, not once for each"
    );
    assert_eq!(mail.queued::<SupportAlert>().len(), 1);

    app.travel(11.minutes());
    refuse(5).await;
    assert_eq!(count_of("support_repeated_refusals").await?, 2);

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
// It asserts nothing on the alerts. The daily summary remembers where it got to in whole seconds of
// the application's clock and reads the sessions by the database's own, so the test lets a minute pass
// before the first summary: within one second the same session would be told twice.
async fn the_tenant_owner_is_mailed_on_a_write_commit_and_on_unmasking(app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    positions(&tenant, 3).await?;
    let (operator, approver) = (
        member(SupportRole::Operator).await?,
        member(SupportRole::Approver).await?,
    );
    let mail = mail::fake();

    commit(&tenant, &operator, &approver, 3).await?;
    let sent = mail.queued::<SupportChangeNotice>();
    assert_eq!(sent.len(), 1);
    let notice = sent[0].mailable();
    assert_eq!(notice.tenant, "maju-jaya");
    assert_eq!(notice.rows, Some(3));
    assert_eq!(notice.table.as_deref(), Some("positions"));
    assert_eq!(notice.ticket, "TKT-300");
    assert_eq!(notice.operator, operator.name);
    assert!(notice.what.contains("diubah"), "{}", notice.what);
    assert!(notice.what.contains("organisasi Anda"), "{}", notice.what);

    // Opening sensitive columns is told once for the session, however many statements read them.
    let pii = open(&operator, &tenant, SupportMode::Pii).await?;
    for _ in 0..2 {
        let statement =
            app::tenancy::support::executor::submit(&pii, &operator, "SELECT email FROM hrms.employees").await?;
        assert_eq!(
            statement.status,
            app::models::StatementStatus::Done,
            "{:?}",
            statement.error
        );
    }
    let sent = mail.queued::<SupportChangeNotice>();
    assert_eq!(sent.len(), 2);
    assert!(
        sent[1].mailable().what.contains("sensitif"),
        "{}",
        sent[1].mailable().what
    );
    assert!(
        sent[1].mailable().what.contains("organisasi Anda"),
        "{}",
        sent[1].mailable().what
    );

    // A read that opens nothing sensitive is told only in the daily summary.
    let ro = open(&operator, &tenant, SupportMode::Ro).await?;
    app::tenancy::support::executor::submit(&ro, &operator, "SELECT id FROM hrms.positions").await?;
    assert_eq!(mail.queued::<SupportChangeNotice>().len(), 2);
    app.travel(1.minutes());
    assert_eq!(app::tenancy::support::alerts::daily_digest().await?, 1);
    assert_eq!(mail.queued::<SupportChangeNotice>().len(), 3);
    assert_eq!(
        app::tenancy::support::alerts::daily_digest().await?,
        0,
        "once for what was done"
    );

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn the_mail_carries_no_data_values(app: Application) -> laravel::Result<()> {
    // Inside the hours support is asked for, whatever the clock of the machine says.
    app.travel_to(jakarta(3, 10));
    let tenant = tenant_with_hrms("maju-jaya").await?;
    positions(&tenant, 101).await?;
    let (operator, approver) = (
        member(SupportRole::Operator).await?,
        member(SupportRole::Approver).await?,
    );
    member(SupportRole::Admin).await?;
    let mail = mail::fake();

    commit(&tenant, &operator, &approver, 101).await?;

    for email in mail.queued::<SupportChangeNotice>() {
        let bodies: Vec<&str> = [email.html(), email.text()].into_iter().flatten().collect();
        assert!(!bodies.is_empty());
        for body in bodies {
            assert!(
                body.contains("maju-jaya") && body.contains("positions") && body.contains("TKT-300"),
                "{body}"
            );
            assert!(body.contains(&operator.name), "{body}");
            for value in ["Rahasia", "quota", "UPDATE", "SELECT", "hrms."] {
                assert!(!body.contains(value), "`{value}` is in the mail: {body}");
            }
        }
    }
    for email in mail.queued::<SupportAlert>() {
        for body in [email.html(), email.text()].into_iter().flatten() {
            for value in ["Rahasia", "UPDATE", "hrms."] {
                assert!(!body.contains(value), "`{value}` is in the alert: {body}");
            }
        }
    }
    assert!(!mail.queued::<SupportChangeNotice>().is_empty());

    Ok(())
}

#[laravel::test(app = app_with_broken_mail)]
async fn mail_failure_does_not_undo_a_commit_but_is_logged(app: Application) -> laravel::Result<()> {
    // Inside the hours support is asked for, whatever the clock of the machine says.
    app.travel_to(jakarta(3, 10));
    let tenant = tenant_with_hrms("maju-jaya").await?;
    positions(&tenant, 3).await?;
    let (operator, approver) = (
        member(SupportRole::Operator).await?,
        member(SupportRole::Approver).await?,
    );

    commit(&tenant, &operator, &approver, 3).await?;

    let changed: Option<String> = inside(&tenant)?
        .query("SELECT count(*)::text FROM hrms.positions WHERE quota = 9")
        .scalar()
        .await?;
    assert_eq!(
        changed.as_deref(),
        Some("3"),
        "the rows are changed whatever the mail did"
    );
    let request = app::models::SupportChangeRequest::first_where(app::models::SupportChangeRequest::id.gt(0))
        .await?
        .unwrap();
    assert_eq!(request.status, ChangeStatus::Executed);
    assert!(
        count_of("support_notice_failed").await? >= 1,
        "the failure is on record"
    );

    Ok(())
}

// January 2040: the 1st is a Sunday, the 2nd a Monday, the 6th a Friday, the 7th a Saturday, the 8th a Sunday.

#[laravel::test(app = app_with_hrms)]
async fn monday_to_friday_at_ten_in_the_morning_is_inside_the_hours(app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;

    for day in 2..=6 {
        assert!(!is_off_hours(&app, &tenant, day, 10, 0).await?, "January {day}, 10:00");
    }

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn the_hours_start_at_seven_and_end_at_nineteen_exactly(app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;

    assert!(is_off_hours(&app, &tenant, 2, 6, 59).await?, "Monday 06:59 is before");
    assert!(
        !is_off_hours(&app, &tenant, 2, 7, 0).await?,
        "Monday 07:00 is the first minute"
    );
    assert!(
        !is_off_hours(&app, &tenant, 2, 18, 59).await?,
        "Monday 18:59 is the last minute"
    );
    assert!(is_off_hours(&app, &tenant, 2, 19, 0).await?, "Monday 19:00 is after");

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn saturday_and_sunday_are_outside_the_hours_all_day(app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;

    for day in [7, 8, 1] {
        for (hour, minute) in [(0, 0), (7, 0), (10, 0), (18, 59), (23, 59)] {
            assert!(
                is_off_hours(&app, &tenant, day, hour, minute).await?,
                "January {day}, {hour}:{minute:02}"
            );
        }
    }

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn the_night_from_friday_to_monday_is_outside_the_hours(app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;

    assert!(
        !is_off_hours(&app, &tenant, 6, 18, 59).await?,
        "Friday 18:59 is still inside"
    );
    assert!(is_off_hours(&app, &tenant, 6, 19, 0).await?, "Friday 19:00");
    assert!(is_off_hours(&app, &tenant, 6, 23, 59).await?, "Friday 23:59");
    assert!(
        is_off_hours(&app, &tenant, 7, 0, 0).await?,
        "Saturday 00:00 comes right after"
    );
    assert!(is_off_hours(&app, &tenant, 8, 23, 59).await?, "Sunday 23:59");
    assert!(
        is_off_hours(&app, &tenant, 9, 0, 0).await?,
        "Monday 00:00 is still before the day"
    );
    assert!(
        !is_off_hours(&app, &tenant, 9, 7, 0).await?,
        "Monday 07:00 begins the week"
    );

    Ok(())
}

// --- operation approvals ----------------------------------------------------------------------------

const APPROVAL_EVENTS: &str = "http://localhost:4001/api/sso-sas/events";

/// A tenant with HRMS, an owner to be told, and the HRMS client that is called, none of it needing a
/// database of the tenant's own.
async fn tenant_for_operations(slug: &str) -> laravel::Result<(Tenant, User)> {
    let (client, _) =
        app::actions::oauth::register_client("HRMS", &["http://localhost:4001/callback".to_owned()], None, true)
            .await?;
    let client = app::actions::oauth::link_to_application(client, "hrms", None).await?;
    app::actions::oauth::set_notification_uris(client, None, Some(APPROVAL_EVENTS)).await?;
    let tenant = laravel::model::create!(Tenant {
        name: format!("PT {slug}"),
        slug: slug,
        status: TenantStatus::Active,
        database_name: Some(format!("db_{}", slug.replace('-', "_"))),
    })
    .await?;
    laravel::model::create!(TenantApplication {
        tenant_id: tenant.id,
        app_code: "HRMS",
        status: ApplicationStatus::Active,
    })
    .await?;
    let owner = User::factory().create().await?;
    laravel::model::create!(Membership {
        tenant_id: tenant.id,
        user_id: Some(owner.id),
        email: owner.email.clone(),
        role: Role::Owner,
        status: MembershipStatus::Active,
    })
    .await?;

    Ok((tenant, owner))
}

fn add_role_request() -> OperationRequest {
    OperationRequest {
        operation: "employees.role.add".to_owned(),
        ticket: "TKT-750".to_owned(),
        reason: "Karyawan dipindahkan ke divisi SDM dan butuh peran baru".to_owned(),
        params: serde_json::json!({ "employee_number": "E-001", "role": "hr_manager" }),
    }
}

async fn request_approval(requester: &User, tenant: &Tenant) -> laravel::Result<SupportOperationApproval> {
    Ok(operation_approvals::request(requester, tenant, &add_role_request())
        .await?
        .expect("requested"))
}

#[laravel::test]
async fn a_new_approval_request_is_mailed_to_approvers_and_admins_but_not_to_its_requester(
    _app: Application,
) -> laravel::Result<()> {
    let (tenant, _) = tenant_for_operations("maju-jaya").await?;
    let (requester, colleague) = (
        member(SupportRole::Operator).await?,
        member(SupportRole::Operator).await?,
    );
    let (approver, admin, other_admin) = (
        member(SupportRole::Approver).await?,
        member(SupportRole::Admin).await?,
        member(SupportRole::Admin).await?,
    );
    let mut away = member(SupportRole::Approver).await?;
    laravel::model::update!(away {
        suspended_at: laravel::now()
    })
    .await?;
    let mail = mail::fake();

    request_approval(&requester, &tenant).await?;

    let told = mail.queued::<SupportAlert>();
    assert_eq!(told.len(), 3, "one each for the approver and the two admins");
    for person in [&approver, &admin, &other_admin] {
        assert_eq!(told.iter().filter(|alert| alert.has_to(&person.email)).count(), 1);
    }
    assert!(
        !told.iter().any(|alert| alert.has_to(&requester.email)),
        "not the one who asked"
    );
    assert!(
        !told.iter().any(|alert| alert.has_to(&colleague.email)),
        "a plain operator decides nothing"
    );
    assert!(
        !told.iter().any(|alert| alert.has_to(&away.email)),
        "nor one who is suspended"
    );

    // An admin who asks is not told of their own request, and the others are.
    let mail = mail::fake();
    operation_approvals::request(&admin, &tenant, &add_role_request())
        .await?
        .expect("requested");
    let told = mail.queued::<SupportAlert>();
    assert!(!told.iter().any(|alert| alert.has_to(&admin.email)));
    assert!(told.iter().any(|alert| alert.has_to(&other_admin.email)));
    assert!(told.iter().any(|alert| alert.has_to(&approver.email)));

    Ok(())
}

#[laravel::test]
async fn the_request_mail_carries_no_params(_app: Application) -> laravel::Result<()> {
    let (tenant, _) = tenant_for_operations("maju-jaya").await?;
    let requester = member(SupportRole::Operator).await?;
    member(SupportRole::Approver).await?;
    let mail = mail::fake();

    let request = request_approval(&requester, &tenant).await?;

    let told = mail.queued::<SupportAlert>();
    let alert = told[0].mailable();
    let everything = format!("{} {}", alert.headline, alert.detail);
    assert!(everything.contains("Tambah peran karyawan"), "{everything}");
    assert!(everything.contains(&tenant.name), "{everything}");
    assert!(everything.contains("TKT-750"), "{everything}");
    assert!(everything.contains(&requester.name), "{everything}");
    for value in ["E-001", "hr_manager", &request.params_sha256] {
        assert!(!everything.contains(value), "{value} is in the mail: {everything}");
    }
    assert_eq!(count_of("support_notice_failed").await?, 0);

    Ok(())
}

#[laravel::test]
async fn a_plain_operator_is_not_mailed_about_requests(_app: Application) -> laravel::Result<()> {
    let (tenant, _) = tenant_for_operations("maju-jaya").await?;
    let requester = member(SupportRole::Operator).await?;
    member(SupportRole::Operator).await?;
    let mail = mail::fake();

    request_approval(&requester, &tenant).await?;

    mail.assert_not_sent::<SupportAlert>();
    assert_eq!(mail.queued::<SupportAlert>().len(), 0, "nobody there can decide it");

    Ok(())
}

/// HRMS doing whatever it was asked: it answers naming the operation of the call.
fn hrms_accepts() -> laravel::http::client::HttpFake {
    laravel::http::client::fake().with(
        "localhost:4001/api/v1/hrms/support/operations/*",
        |sent: &laravel::http::client::Request| {
            let operation = sent.url().rsplit('/').next().unwrap_or_default().to_owned();

            laravel::http::client::response().json(serde_json::json!({
                "data": { "operation": operation, "changed": true, "summary": "Selesai." },
                "correlation_id": "sup-1",
            }))
        },
    )
}

#[laravel::test]
async fn the_owner_mail_after_an_approved_operation_names_the_approver(_app: Application) -> laravel::Result<()> {
    let (tenant, owner) = tenant_for_operations("maju-jaya").await?;
    let requester = member(SupportRole::Operator).await?;
    let approver = member(SupportRole::Approver).await?;
    let request = request_approval(&requester, &tenant).await?;
    operation_approvals::approve(request.id, &approver, &request.params_sha256)
        .await?
        .expect("approved");
    let _http = hrms_accepts();
    let mail = mail::fake();

    operation_approvals::carry_out(request.id, &requester)
        .await?
        .expect("carried out");

    let told = mail.queued::<SupportChangeNotice>();
    assert_eq!(told.len(), 1);
    assert!(told[0].has_to(&owner.email));
    let what = &told[0].mailable().what;
    assert!(what.contains("Tambah peran karyawan"), "{what}");
    assert!(what.contains(&format!("disetujui oleh {}", approver.name)), "{what}");
    assert!(!what.contains("E-001") && !what.contains("hr_manager"), "{what}");

    Ok(())
}

#[laravel::test]
async fn the_owner_mail_of_an_operation_without_approval_names_nobody(_app: Application) -> laravel::Result<()> {
    let (tenant, _) = tenant_for_operations("maju-jaya").await?;
    let requester = member(SupportRole::Operator).await?;
    let _http = hrms_accepts();
    let mail = mail::fake();
    let remove = OperationRequest {
        operation: "employees.role.remove".to_owned(),
        ticket: "TKT-751".to_owned(),
        reason: "Karyawan tidak lagi mengelola cuti sejak pindah".to_owned(),
        params: serde_json::json!({ "employee_number": "E-001", "role": "hr_officer" }),
    };

    app::tenancy::support::operation_runner::run(&requester, &tenant, &remove)
        .await?
        .expect("ran");

    let told = mail.queued::<SupportChangeNotice>();
    let what = &told[0].mailable().what;
    assert!(!what.contains("disetujui"), "{what}");

    Ok(())
}

#[laravel::test]
async fn the_admin_alert_for_a_high_risk_success_names_the_approver(_app: Application) -> laravel::Result<()> {
    let (tenant, _) = tenant_for_operations("maju-jaya").await?;
    let requester = member(SupportRole::Operator).await?;
    let approver = member(SupportRole::Approver).await?;
    let admin = member(SupportRole::Admin).await?;
    let request = request_approval(&requester, &tenant).await?;
    operation_approvals::approve(request.id, &approver, &request.params_sha256)
        .await?
        .expect("approved");
    let _http = hrms_accepts();
    let mail = mail::fake();

    operation_approvals::carry_out(request.id, &requester)
        .await?
        .expect("carried out");

    let alerts = mail.queued::<SupportAlert>();
    let for_admin = alerts
        .iter()
        .find(|alert| alert.has_to(&admin.email) && alert.mailable().headline.contains("berisiko tinggi"))
        .expect("the admin was told");
    let detail = &for_admin.mailable().detail;
    assert!(
        detail.contains(&format!("disetujui oleh {}", approver.name)),
        "{detail}"
    );
    assert!(detail.contains(&requester.name), "{detail}");
    assert_eq!(count_of("support_high_risk_operation").await?, 1);

    Ok(())
}

#[laravel::test(app = app_with_broken_mail)]
async fn a_mail_failure_does_not_undo_the_request_and_is_logged(_app: Application) -> laravel::Result<()> {
    let (tenant, _) = tenant_for_operations("maju-jaya").await?;
    let requester = member(SupportRole::Operator).await?;
    member(SupportRole::Approver).await?;

    let request = request_approval(&requester, &tenant).await?;

    assert_eq!(
        SupportOperationApproval::find_or_fail(request.id).await?.status,
        app::models::ApprovalStatus::Pending,
        "the request is kept whatever the mail did"
    );
    assert!(
        count_of("support_notice_failed").await? >= 1,
        "the failure is on record"
    );

    Ok(())
}
