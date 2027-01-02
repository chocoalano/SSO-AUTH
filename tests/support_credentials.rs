//! What the support worker must not let out when its own login fails: the password and the address
//! it signs in with. The other tests of the console look at what the database says when a statement
//! is bad; these look at what the platform says when the door to the database cannot be opened, in
//! every place an operator or a log reader could see it.

use std::sync::Mutex;

use app::actions::tenants;
use app::config::tenancy::Tenancy;
use app::models::{
    StatementStatus, SupportEvent, SupportMode, SupportRole, SupportSession, SupportStatement, Tenant, User,
};
use app::tenancy::migrator::TenantMigrations;
use app::tenancy::support::executor;
use app::tenancy::{self};
use laravel::db::AnyConnection;
use laravel::db::sqlx::AssertSqlSafe;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::json;

const TWO_FACTOR: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
/// A password no other test or configuration uses, so that finding it anywhere means it leaked.
const SENTINEL: &str = "Sentinel-Password-4f9c1d2e7b8a-Zq";
/// Nothing listens here, so every connection to it is refused.
const CLOSED_PORT: &str = "127.0.0.1:1";

/// Everything the application reported while these tests ran, as text.
static REPORTED: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn reported() -> Vec<String> {
    REPORTED.lock().unwrap().clone()
}

fn login_url(prefix: &str, mode: &str) -> String {
    format!(
        "postgres://{}:{SENTINEL}@{CLOSED_PORT}/postgres",
        app::testing::support_login(prefix, mode)
    )
}

/// An application whose three support logins are well formed but lead nowhere, and that keeps what
/// it reports so that a test can read it. `debug` is what a developer has and a server must not.
fn builder(debug: bool) -> laravel::foundation::ApplicationBuilder {
    app::testing::configure()
        .with_env("APP_DEBUG", if debug { "true" } else { "false" })
        .with_services(|app| {
            app.instance(TenantMigrations::bundled());
        })
        .with_config(|config, _| {
            let settings = config.section_mut::<Tenancy>();
            let prefix = settings.prefix.clone();
            settings.support_ro_url = Some(login_url(&prefix, "ro"));
            settings.support_pii_url = Some(login_url(&prefix, "pii"));
            settings.support_rw_url = Some(login_url(&prefix, "rw"));
        })
        .with_errors(|errors, _| {
            errors.report_all(|error| {
                let text = format!("{error} | {error:?} | {:?}", error.chain().collect::<Vec<_>>());
                REPORTED.lock().unwrap().push(text);
            });
        })
}

fn app_with_logins_that_fail() -> Application {
    builder(true).create()
}

fn app_with_logins_that_fail_as_in_production() -> Application {
    builder(false).create()
}

/// The one place the address of the server is known to come out: the framework's own sentence for a
/// refused connection, which is in the server's log and in a debug page (`laravel-rust-database`,
/// `db/pools.rs` where it builds "couldn't connect to database .. at `<address>`"). It is a known
/// limit (`docs/support-access-security.md`, K1), allowed here only inside that sentence and only
/// where a developer or the server's own log reader sees it; never in a row, a tenant's log or a
/// production response, which the tests below hold to the strictest rule.
fn without_the_framework_sentence(seen: &str) -> String {
    seen.replace(&format!("at `{CLOSED_PORT}`"), "at `[alamat]`")
}

/// What must never appear in anything an operator, a log reader or a tenant can see. `with_address`
/// says whether the address of the server counts as well as the way to sign in.
fn secrets(with_address: bool) -> Vec<String> {
    let settings = laravel::config().section::<Tenancy>().clone();
    let prefix = settings.prefix.clone();

    let mut secrets = vec![
        SENTINEL.to_owned(),
        settings.shared_password.clone(),
        login_url(&prefix, "ro"),
        login_url(&prefix, "pii"),
        login_url(&prefix, "rw"),
        format!(":{SENTINEL}@"),
        "postgres://".to_owned(),
        "postgresql://".to_owned(),
        "TENANCY_".to_owned(),
        "password=".to_owned(),
    ];
    if with_address {
        secrets.push(CLOSED_PORT.to_owned());
    }
    for mode in ["ro", "pii", "rw"] {
        secrets.push(app::testing::support_password(mode));
    }

    secrets
}

fn assert_no_secret(seen: &str, where_: &str, with_address: bool) {
    for secret in secrets(with_address) {
        assert!(!seen.contains(&secret), "`{secret}` appears in {where_}:\n{seen}");
    }
}

async fn tenant_with_hrms(slug: &str) -> laravel::Result<Tenant> {
    let owner = User::factory().create().await?;
    let tenant = tenants::create(&owner, slug, slug).await?;
    tenants::activate(&tenant, "hrms").await?;

    Tenant::find_or_fail(tenant.id).await
}

async fn operator() -> laravel::Result<User> {
    let user = User::factory()
        .with_two_factor(TWO_FACTOR)
        .support(SupportRole::Operator)
        .create()
        .await?;

    User::find_or_fail(user.id).await
}

/// A session as `open` leaves it, without the record in the tenant that `open` asks the worker for:
/// with a login that fails there is no way to write it, and opening would close the session again.
async fn session_in(tenant: &Tenant, operator: &User, mode: SupportMode) -> laravel::Result<SupportSession> {
    create!(SupportSession {
        tenant_id: tenant.id,
        operator_id: operator.id,
        ticket: "TKT-900",
        reason: "Memeriksa laporan karyawan yang selisih",
        mode: mode,
        expires_at: laravel::now().plus(60.minutes()).timestamp(),
    })
    .await
}

fn inside(tenant: &Tenant) -> laravel::Result<AnyConnection> {
    tenancy::admin(Some(tenant.database_name.as_deref().unwrap()))
}

async fn tenant_log(tenant: &Tenant) -> laravel::Result<String> {
    let text: Option<String> = inside(tenant)?
        .query(AssertSqlSafe(
            "SELECT coalesce(string_agg(kind || ' ' || detail || ' ' || recorded_by, E'\\n'), '') FROM core.support_events"
                .to_owned(),
        ))
        .scalar()
        .await?;

    Ok(text.unwrap_or_default())
}

/// Every row the platform keeps about sessions, statements and their events, as text.
async fn platform_rows() -> laravel::Result<String> {
    let mut seen = String::new();
    for statement in SupportStatement::query().get().await? {
        seen.push_str(&format!("{statement:?}\n"));
    }
    for event in SupportEvent::query().get().await? {
        seen.push_str(&format!("{event:?}\n"));
    }
    for session in SupportSession::query().get().await? {
        seen.push_str(&format!("{session:?}\n"));
    }

    Ok(seen)
}

#[laravel::test(app = app_with_logins_that_fail)]
async fn a_support_login_that_cannot_connect_is_reported_without_its_password_or_address(
    _app: Application,
) -> laravel::Result<()> {
    REPORTED.lock().unwrap().clear();
    let tenant = tenant_with_hrms("maju-jaya").await?;
    let operator = operator().await?;
    let mut seen = String::new();

    for mode in [SupportMode::Ro, SupportMode::Pii] {
        let session = session_in(&tenant, &operator, mode).await?;
        let statement = executor::submit(&session, &operator, "SELECT id FROM hrms.employees").await?;
        let statement = SupportStatement::find_or_fail(statement.id).await?;

        // The statement ends as an error, says what went wrong in its own words, and is on record.
        assert_eq!(statement.status, StatementStatus::Error, "{mode:?}");
        let error = statement.error.clone().expect("what went wrong");
        assert!(error.contains("database tenant"), "{error}");
        assert!(executor::result(statement.id, &operator).await?.is_none());
        seen.push_str(&format!("{statement:?}\n"));
    }

    // The failure was really reported, so that the checks below are not about nothing.
    let reports = reported();
    assert!(!reports.is_empty(), "the failing login was not reported at all");
    seen.push_str(&platform_rows().await?);
    seen.push_str(&tenant_log(&tenant).await?);

    assert_no_secret(&seen, "a row of the platform or of the tenant", true);
    // The server's own log says which server it could not reach (known limit K1), in the
    // framework's sentence and nowhere else; it never says how to sign in.
    let reports = reports.join("\n");
    assert_no_secret(&reports, "what the application reported", false);
    assert_no_secret(
        &without_the_framework_sentence(&reports),
        "what the application reported",
        true,
    );

    Ok(())
}

/// Opens a session and asks a statement through the console's own routes, and returns every body
/// the person on the other side was sent.
async fn console_bodies(app: &Application) -> laravel::Result<String> {
    REPORTED.lock().unwrap().clear();
    let tenant = tenant_with_hrms("maju-jaya").await?;
    let operator = operator().await?;
    let proof = json!({ "auth_time": laravel::now().timestamp().as_second() });
    let mut bodies = String::new();

    // Opening a session writes it down in the tenant first, which the failing login cannot do.
    let opening = app
        .post(format!("/superadmin/tenants/{}/support-sessions", tenant.slug))
        .acting_as(&operator)
        .with_session(proof.clone())
        .json(json!({ "ticket": "TKT-901", "reason": "Memeriksa laporan yang selisih", "mode": "ro" }))
        .await;
    bodies.push_str(&format!("{}\n{}\n", opening.status(), opening.text()));
    // A session nobody could write down is not left open.
    assert!(
        SupportSession::query()
            .get()
            .await?
            .iter()
            .all(|session| session.is_closed())
    );

    let session = session_in(&tenant, &operator, SupportMode::Ro).await?;
    let asked = app
        .post(format!("/superadmin/support-sessions/{}/statements", session.id))
        .acting_as(&operator)
        .with_session(proof)
        .json(json!({ "sql": "SELECT id FROM hrms.employees" }))
        .await;
    asked.assert_redirect();
    bodies.push_str(&asked.text());
    let statement = SupportStatement::query().first_or_fail().await?;
    assert_eq!(statement.status, StatementStatus::Error);

    let shown = app
        .get(format!("/superadmin/support-statements/{}", statement.id))
        .acting_as(&operator)
        .await;
    shown.assert_ok();
    assert_eq!(shown.json()["status"], "error");
    bodies.push_str(&shown.text());
    let page = app
        .get(format!("/superadmin/support-sessions/{}", session.id))
        .acting_as(&operator)
        .await;
    page.assert_ok();
    bodies.push_str(&page.text());

    assert!(!reported().is_empty(), "the failing login was not reported at all");

    Ok(bodies)
}

#[laravel::test(app = app_with_logins_that_fail_as_in_production)]
async fn the_responses_of_the_console_carry_nothing_of_a_failing_login(app: Application) -> laravel::Result<()> {
    let bodies = console_bodies(&app).await?;

    assert_no_secret(&bodies, "a response of the console", true);

    Ok(())
}

/// A developer's debug page names the server it could not reach; the password and the address to
/// sign in with stay out of it all the same.
#[laravel::test(app = app_with_logins_that_fail)]
async fn even_with_debugging_on_the_console_never_shows_how_the_login_signs_in(
    app: Application,
) -> laravel::Result<()> {
    let bodies = console_bodies(&app).await?;

    assert_no_secret(&bodies, "a response of the console in debug mode", false);
    assert_no_secret(
        &without_the_framework_sentence(&bodies),
        "a response in debug mode",
        true,
    );

    Ok(())
}
