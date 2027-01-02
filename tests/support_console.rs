//! The support console as people reach it: who may open it, what a session and a statement need
//! to be asked for, and that each person sees their own sessions and answers and no one else's.

use app::actions::tenants;
use app::models::{
    ClosedBy, StatementStatus, SupportMode, SupportRole, SupportSession, SupportStatement, Tenant, User,
};
use app::tenancy::migrator::TenantMigrations;
use app::tenancy::support::{executor, session};
use laravel::testing::prelude::*;
use serde_json::json;

const SECRET: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";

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

async fn operator() -> laravel::Result<User> {
    person(Some(SupportRole::Operator)).await
}

async fn tenant_with_hrms(slug: &str) -> laravel::Result<Tenant> {
    let owner = person(None).await?;
    let tenant = tenants::create(&owner, slug, slug).await?;
    tenants::activate(&tenant, "hrms").await?;

    Tenant::find_or_fail(tenant.id).await
}

/// A person who has just proved themselves with a code, so that a change is accepted.
fn proof() -> serde_json::Value {
    json!({ "auth_time": laravel::now().timestamp().as_second() })
}

fn sessions_of(tenant: &Tenant) -> String {
    format!("/superadmin/tenants/{}/support-sessions", tenant.slug)
}

async fn opened_by(operator: &User, tenant: &Tenant) -> laravel::Result<SupportSession> {
    session::open(
        operator,
        tenant,
        "TKT-7",
        "Memeriksa data karyawan yang hilang",
        SupportMode::Ro,
    )
    .await
}

#[laravel::test(app = app_with_hrms)]
async fn only_support_operators_can_open_a_session(app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    let body = json!({ "ticket": "TKT-1", "reason": "Memeriksa laporan yang selisih", "mode": "ro" });

    app.get("/superadmin/support-sessions")
        .await
        .assert_redirect_to("/login");
    // A guest asking for JSON is told so, rather than sent to the sign-in page.
    app.post(sessions_of(&tenant))
        .json(body.clone())
        .await
        .assert_status(401);

    // A person with no role, a tenant owner, and a superadmin are all told there is nothing here.
    let plain = person(None).await?;
    let superadmin = User::factory().with_two_factor(SECRET).superadmin().create().await?;
    let superadmin = User::find_or_fail(superadmin.id).await?;
    for who in [&plain, &superadmin] {
        app.get("/superadmin/support-sessions")
            .acting_as(who)
            .await
            .assert_not_found();
        app.post(sessions_of(&tenant))
            .acting_as(who)
            .with_session(proof())
            .json(body.clone())
            .await
            .assert_not_found();
    }
    assert_eq!(SupportSession::query().count().await?, 0);

    // The role without the second step goes to set it up first.
    let without = User::factory().support(SupportRole::Operator).create().await?;
    let without = User::find_or_fail(without.id).await?;
    app.get("/superadmin/support-sessions")
        .acting_as(&without)
        .await
        .assert_redirect_to("/account");

    let operator = operator().await?;
    let opened = app
        .post(sessions_of(&tenant))
        .acting_as(&operator)
        .with_session(proof())
        .json(body)
        .await;
    opened.assert_redirect();
    let session = SupportSession::query().first_or_fail().await?;
    assert_eq!(session.operator_id, operator.id);
    assert_eq!(session.tenant_id, tenant.id);
    assert_eq!(session.mode, SupportMode::Ro);
    opened.assert_redirect_to(format!("/superadmin/support-sessions/{}", session.id));

    app.get(format!("/superadmin/support-sessions/{}", session.id))
        .acting_as(&operator)
        .await
        .assert_inertia()
        .component("superadmin/Support")
        .equals("session.ticket", "TKT-1")
        .equals("session.tenant.slug", "maju-jaya")
        .equals("session.usable", true);

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn a_change_needs_the_authenticator_code_like_every_other_change_in_the_panel(
    app: Application,
) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    let operator = operator().await?;

    app.post(sessions_of(&tenant))
        .acting_as(&operator)
        .json(json!({ "ticket": "TKT-1", "reason": "Memeriksa laporan yang selisih", "mode": "ro" }))
        .await
        .assert_invalid(&["code"]);
    assert_eq!(SupportSession::query().count().await?, 0);

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn ticket_and_reason_are_required_and_pii_needs_a_longer_reason(app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    let operator = operator().await?;
    let send = |body: serde_json::Value| {
        app.post(sessions_of(&tenant))
            .acting_as(&operator)
            .with_session(proof())
            .json(body)
    };

    send(json!({ "ticket": "", "reason": "Memeriksa laporan", "mode": "ro" }))
        .await
        .assert_invalid(&["ticket"]);
    send(json!({ "ticket": "TKT-1", "reason": "  ", "mode": "ro" }))
        .await
        .assert_invalid(&["reason"]);
    send(json!({ "ticket": "TKT-1", "reason": "Memeriksa laporan", "mode": "root" }))
        .await
        .assert_invalid(&["mode"]);
    send(json!({ "ticket": "TKT-1", "reason": "Memeriksa laporan", "mode": "rw" }))
        .await
        .assert_invalid(&["mode"]);
    send(json!({ "ticket": "TKT-1", "reason": "Memeriksa laporan", "mode": "pii" }))
        .await
        .assert_invalid(&["pii_reason"]);
    send(json!({ "ticket": "TKT-1", "reason": "Memeriksa laporan", "mode": "pii", "pii_reason": "terlalu pendek" }))
        .await
        .assert_invalid(&["pii_reason"]);
    // The extra reason does not unlock anything for the plain mode.
    assert_eq!(SupportSession::query().count().await?, 0);

    send(json!({
        "ticket": "TKT-1",
        "reason": "Memeriksa laporan",
        "mode": "pii",
        "pii_reason": "Pemilik meminta kami melihat alamat surel yang salah ketik"
    }))
    .await
    .assert_redirect();
    let opened = SupportSession::query().first_or_fail().await?;
    assert_eq!(opened.mode, SupportMode::Pii);
    assert!(
        opened.reason.contains("alamat surel yang salah ketik"),
        "{}",
        opened.reason
    );
    assert!(opened.reason.contains("Memeriksa laporan"));

    // A tenant that is closed is not an address for a session.
    app.command("tenants:suspend maju-jaya").await.assert_successful();
    send(json!({ "ticket": "TKT-2", "reason": "Memeriksa laporan", "mode": "ro" }))
        .await
        .assert_invalid(&["tenant"]);
    assert_eq!(SupportSession::query().count().await?, 1);

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn a_sensitive_reason_that_does_not_fit_with_the_reason_is_refused_on_its_own_field(
    app: Application,
) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    let operator = operator().await?;
    let send = |body: serde_json::Value| {
        app.post(sessions_of(&tenant))
            .acting_as(&operator)
            .with_session(proof())
            .json(body)
    };
    let said = |length: usize| "a".repeat(length);

    // Each fits alone, and together with the words that join them they do not.
    send(json!({ "ticket": "TKT-1", "reason": said(900), "mode": "pii", "pii_reason": said(200) }))
        .await
        .assert_invalid(&["pii_reason"]);
    // Nobody needs more than a session's whole reason to say why sensitive columns are opened.
    send(json!({ "ticket": "TKT-1", "reason": "Memeriksa laporan", "mode": "pii", "pii_reason": said(5_000) }))
        .await
        .assert_invalid(&["pii_reason"]);
    assert_eq!(SupportSession::query().count().await?, 0);

    // What fits is opened, to the very edge.
    let joined = "\n\nAlasan membuka data sensitif: ".chars().count();
    send(json!({
        "ticket": "TKT-1",
        "reason": said(500),
        "mode": "pii",
        "pii_reason": said(1_000 - 500 - joined)
    }))
    .await
    .assert_redirect();
    assert_eq!(
        SupportSession::query().first_or_fail().await?.reason.chars().count(),
        1_000
    );

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn a_statement_that_is_too_long_says_the_limit_the_guard_keeps(app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    let operator = operator().await?;
    let session = opened_by(&operator, &tenant).await?;

    let refused = app
        .post(format!("/superadmin/support-sessions/{}/statements", session.id))
        .acting_as(&operator)
        .with_session(proof())
        .json(json!({ "sql": format!("SELECT '{}'", "a".repeat(20_001)) }))
        .await;

    refused.assert_invalid(&["sql"]);
    let limit = app::tenancy::support::guard::MAX_LENGTH.to_string();
    let spelled = format!("{}.{}", &limit[..limit.len() - 3], &limit[limit.len() - 3..]);
    refused.assert_json_path(
        "errors.sql.0",
        format!("Pernyataan terlalu panjang. Batasnya {spelled} karakter."),
    );

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn a_result_is_visible_only_to_the_operator_of_the_session(app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    let owner = operator().await?;
    let colleague = operator().await?;
    let admin = person(Some(SupportRole::Admin)).await?;
    let session = opened_by(&owner, &tenant).await?;
    let statement = executor::submit(&session, &owner, "SELECT 41 + 1 AS jawaban").await?;
    assert_eq!(statement.status, StatementStatus::Done);
    let path = format!("/superadmin/support-statements/{}", statement.id);

    app.get(&path)
        .acting_as(&owner)
        .await
        .assert_successful()
        .assert_json_path("status", "done")
        .assert_json_path("result.columns.0", "jawaban")
        .assert_json_path("result.rows.0.0", "42")
        .assert_json_path("result.truncated", false);

    for other in [&colleague, &admin] {
        app.get(&path).acting_as(other).await.assert_not_found();
        app.get(format!("/superadmin/support-sessions/{}", session.id))
            .acting_as(other)
            .await
            .assert_not_found();
    }
    // Another person's list has nothing of it either.
    app.get("/superadmin/support-sessions")
        .acting_as(&colleague)
        .await
        .assert_inertia()
        .equals("sessions", json!([]));
    app.get("/superadmin/support-statements/9999999")
        .acting_as(&owner)
        .await
        .assert_not_found();

    Ok(())
}

/// The page polls this path, so it must not be a way to read what the executor no longer gives.
#[laravel::test(app = app_with_hrms)]
async fn polling_a_result_after_the_session_ran_out_shows_the_statement_but_not_what_it_read(
    app: Application,
) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    let owner = operator().await?;
    let session = opened_by(&owner, &tenant).await?;
    app.travel_to(session.expires_at.minus(5.minutes()));
    let statement = executor::submit(&session, &owner, "SELECT 41 + 1 AS jawaban").await?;
    let path = format!("/superadmin/support-statements/{}", statement.id);
    app.get(&path)
        .acting_as(&owner)
        .await
        .assert_successful()
        .assert_json_path("result.rows.0.0", "42");

    app.travel_to(session.expires_at);

    app.get(&path)
        .acting_as(&owner)
        .await
        .assert_successful()
        .assert_json_path("status", "done")
        .assert_json_path("result", serde_json::Value::Null);

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn an_operator_cannot_use_another_operators_session(app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    let owner = operator().await?;
    let colleague = operator().await?;
    let session = opened_by(&owner, &tenant).await?;

    app.post(format!("/superadmin/support-sessions/{}/statements", session.id))
        .acting_as(&colleague)
        .with_session(proof())
        .json(json!({ "sql": "SELECT 1" }))
        .await
        .assert_not_found();
    app.delete(format!("/superadmin/support-sessions/{}", session.id))
        .acting_as(&colleague)
        .with_session(proof())
        .await
        .assert_not_found();

    assert!(!SupportSession::find_or_fail(session.id).await?.is_closed());
    assert_eq!(SupportStatement::query().count().await?, 0);

    // The owner can, and the statement is recorded and run.
    app.post(format!("/superadmin/support-sessions/{}/statements", session.id))
        .acting_as(&owner)
        .with_session(proof())
        .json(json!({ "sql": "SELECT 1" }))
        .await
        .assert_redirect_to(format!("/superadmin/support-sessions/{}", session.id));
    let statement = SupportStatement::query().first_or_fail().await?;
    assert_eq!(statement.status, StatementStatus::Done);

    // And so can the owner close it, which a closed session then refuses to talk to.
    app.delete(format!("/superadmin/support-sessions/{}", session.id))
        .acting_as(&owner)
        .with_session(proof())
        .await
        .assert_redirect();
    assert_eq!(
        SupportSession::find_or_fail(session.id).await?.closed_by,
        Some(ClosedBy::Operator)
    );

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn a_plain_tenant_owner_cannot_reach_the_console(app: Application) -> laravel::Result<()> {
    let owner = person(None).await?;
    let tenant = tenants::create(&owner, "PT Maju Jaya", "maju-jaya").await?;
    tenants::activate(&tenant, "hrms").await?;
    let tenant = Tenant::find_or_fail(tenant.id).await?;
    let operator = operator().await?;
    let session = opened_by(&operator, &tenant).await?;
    let statement = executor::submit(&session, &operator, "SELECT 1").await?;

    for path in [
        "/superadmin/support-sessions".to_owned(),
        format!("/superadmin/support-sessions/{}", session.id),
        format!("/superadmin/support-statements/{}", statement.id),
    ] {
        app.get(&path).acting_as(&owner).await.assert_not_found();
    }
    app.post(sessions_of(&tenant))
        .acting_as(&owner)
        .with_session(proof())
        .json(json!({ "ticket": "TKT-1", "reason": "Ingin melihat sendiri", "mode": "ro" }))
        .await
        .assert_not_found();
    app.post(format!("/superadmin/support-sessions/{}/statements", session.id))
        .acting_as(&owner)
        .with_session(proof())
        .json(json!({ "sql": "SELECT 1" }))
        .await
        .assert_not_found();
    app.delete(format!("/superadmin/support-sessions/{}", session.id))
        .acting_as(&owner)
        .with_session(proof())
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test(app = app_with_hrms)]
async fn the_page_shows_masked_columns_as_not_available(app: Application) -> laravel::Result<()> {
    let tenant = tenant_with_hrms("maju-jaya").await?;
    let operator = operator().await?;
    let plain = opened_by(&operator, &tenant).await?;
    let sensitive = session::open(
        &operator,
        &tenant,
        "TKT-8",
        "Memeriksa alamat surel yang salah ketik",
        SupportMode::Pii,
    )
    .await?;

    let denied = executor::submit(&plain, &operator, "SELECT email FROM hrms.employees").await?;
    assert_eq!(denied.status, StatementStatus::Error);

    let page = app
        .get(format!("/superadmin/support-sessions/{}", plain.id))
        .acting_as(&operator)
        .await;
    page.assert_inertia()
        .component("superadmin/Support")
        .equals("session.sensitive", false)
        .equals("statements.0.id", denied.id)
        .equals("statements.0.status", "error")
        .equals("statements.0.unavailable", true);
    app.get(format!("/superadmin/support-sessions/{}", sensitive.id))
        .acting_as(&operator)
        .await
        .assert_inertia()
        .equals("session.sensitive", true);

    // A statement that failed for another reason is not mistaken for a column that is closed.
    let missing = executor::submit(&plain, &operator, "SELECT id FROM hrms.tidak_ada").await?;
    app.get(format!("/superadmin/support-sessions/{}", plain.id))
        .acting_as(&operator)
        .await
        .assert_inertia()
        .equals("statements.0.id", missing.id)
        .equals("statements.0.unavailable", false);

    Ok(())
}
