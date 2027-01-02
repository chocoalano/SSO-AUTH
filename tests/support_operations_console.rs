//! The support team's page for named operations: who may run one, what a run needs to be asked
//! for, and what the tenant's page shows of them.

use app::actions::oauth;
use app::models::{
    ApplicationStatus, Membership, MembershipStatus, OperationStatus, Role, SupportOperation, SupportRole, Tenant,
    TenantApplication, TenantStatus, User,
};
use laravel::http::client::{self, HttpFake};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

const SECRET: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
const EVENTS: &str = "http://localhost:4001/api/sso-sas/events";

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

fn ok() -> HttpFake {
    client::fake().with(
        "localhost:4001/api/v1/hrms/support/operations/*",
        client::response().json(json!({
            "data": { "operation": "employees.role.remove", "changed": true, "summary": "Peran dicabut." },
            "correlation_id": "sup-1",
        })),
    )
}

/// A person who has just proved themselves with a code, so that a change is accepted.
fn proof() -> Value {
    json!({ "auth_time": laravel::now().timestamp().as_second() })
}

fn runs_of(tenant: &Tenant) -> String {
    format!("/superadmin/tenants/{}/support-operations", tenant.slug)
}

fn body() -> Value {
    json!({
        "operation": "employees.role.remove",
        "ticket": "TKT-700",
        "reason": "Karyawan pindah divisi dan tidak lagi mengelola cuti",
        "params": { "employee_number": "E-001", "role": "hr_officer" },
    })
}

#[laravel::test]
async fn only_support_operators_can_run_an_operation(app: Application) -> laravel::Result<()> {
    hrms().await?;
    let tenant = tenant_named("maju-jaya").await?;
    let http = ok();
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

    for who in [&plain, &owner, &superadmin] {
        app.post(runs_of(&tenant))
            .acting_as(who)
            .with_session(proof())
            .json(body())
            .await
            .assert_not_found();
    }
    app.post(runs_of(&tenant)).json(body()).await.assert_status(401);
    assert_eq!(SupportOperation::query().count().await?, 0);
    http.assert_nothing_sent();

    Ok(())
}

#[laravel::test]
async fn an_operator_without_two_factor_goes_to_the_account_page(app: Application) -> laravel::Result<()> {
    hrms().await?;
    let tenant = tenant_named("maju-jaya").await?;
    let without = User::factory().support(SupportRole::Operator).create().await?;
    let without = User::find_or_fail(without.id).await?;

    app.post(runs_of(&tenant))
        .acting_as(&without)
        .with_session(proof())
        .json(body())
        .await
        .assert_redirect_to("/account");
    assert_eq!(SupportOperation::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn a_change_needs_the_authenticator_code(app: Application) -> laravel::Result<()> {
    hrms().await?;
    let tenant = tenant_named("maju-jaya").await?;
    let operator = operator().await?;
    let http = ok();

    app.post(runs_of(&tenant))
        .acting_as(&operator)
        .json(body())
        .await
        .assert_invalid(&["code"]);

    assert_eq!(SupportOperation::query().count().await?, 0);
    http.assert_nothing_sent();

    Ok(())
}

#[laravel::test]
async fn ticket_reason_operation_and_params_are_validated(app: Application) -> laravel::Result<()> {
    hrms().await?;
    let tenant = tenant_named("maju-jaya").await?;
    let operator = operator().await?;
    let http = ok();
    let send = |change: &dyn Fn(&mut Value)| {
        let mut sent = body();
        change(&mut sent);

        app.post(runs_of(&tenant))
            .acting_as(&operator)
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
    send(&|b| b["params"]["employee_number"] = json!("E-\n001"))
        .await
        .assert_invalid(&["params.employee_number"]);
    send(&|b| b["params"]["extra"] = json!("x"))
        .await
        .assert_invalid(&["params.extra"]);
    send(&|b| {
        b["params"].as_object_mut().unwrap().remove("role");
    })
    .await
    .assert_invalid(&["params.role"]);

    assert_eq!(SupportOperation::query().count().await?, 0);
    http.assert_nothing_sent();

    Ok(())
}

#[laravel::test]
async fn an_operation_that_needs_approval_shows_the_clear_refusal(app: Application) -> laravel::Result<()> {
    hrms().await?;
    let tenant = tenant_named("maju-jaya").await?;
    let operator = operator().await?;
    let http = ok();
    let mut risky = body();
    risky["operation"] = json!("employees.role.add");
    risky["params"]["role"] = json!("hr_manager");

    let response = app
        .post(runs_of(&tenant))
        .acting_as(&operator)
        .with_session(proof())
        .json(risky)
        .await;

    response.assert_invalid(&["operation"]);
    response.assert_invalid_messages(&[(
        "operation",
        "Operasi ini butuh persetujuan orang kedua. Ajukan permintaan persetujuan lebih dulu; operasi baru berjalan setelah disetujui.",
    )]);
    assert_eq!(SupportOperation::query().count().await?, 0);
    http.assert_nothing_sent();

    Ok(())
}

#[laravel::test]
async fn a_run_writes_one_row_and_redirects_to_the_tab_with_the_outcome(app: Application) -> laravel::Result<()> {
    hrms().await?;
    let tenant = tenant_named("maju-jaya").await?;
    let operator = operator().await?;
    let http = ok();

    let response = app
        .post(runs_of(&tenant))
        .acting_as(&operator)
        .with_session(proof())
        .json(body())
        .await;

    response.assert_redirect();
    response.assert_redirect_to("/superadmin/tenants/maju-jaya?tab=support");
    http.assert_sent_count(1);
    let run = SupportOperation::query().first_or_fail().await?;
    assert_eq!(run.status, OperationStatus::Succeeded);
    assert_eq!(run.operator_id, operator.id);
    assert_eq!(run.tenant_id, tenant.id);
    assert_eq!(run.ticket, "TKT-700");

    let page = app
        .get(format!("/superadmin/support-operations/{}", run.id))
        .acting_as(&operator)
        .await;
    page.assert_ok();
    page.assert_json_path("operation", "employees.role.remove");
    page.assert_json_path("status", "succeeded");

    // Someone else of the team does not read another's run, but an admin reads them all.
    let other = self::operator().await?;
    app.get(format!("/superadmin/support-operations/{}", run.id))
        .acting_as(&other)
        .await
        .assert_not_found();
    let admin = person(Some(SupportRole::Admin)).await?;
    app.get(format!("/superadmin/support-operations/{}", run.id))
        .acting_as(&admin)
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test]
async fn the_tab_props_list_operations_and_the_tenants_history_for_support_only(
    app: Application,
) -> laravel::Result<()> {
    hrms().await?;
    let tenant = tenant_named("maju-jaya").await?;
    let operator = operator().await?;
    let _http = ok();
    for _ in 0..2 {
        app.post(runs_of(&tenant))
            .acting_as(&operator)
            .with_session(proof())
            .json(body())
            .await
            .assert_redirect();
    }
    // A support operator who is also a superadmin sees the tab; a superadmin alone does not.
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
        .has_count("operations", 5)
        .has_count("operationRuns", 2)
        .equals("operations.0.name", "employees.role.add")
        .equals("operations.0.approval", true)
        .equals("operations.0.risk", "high")
        .equals("operations.0.params.0.name", "employee_number")
        .equals("operationRuns.0.operation", "employees.role.remove")
        .equals("operationRuns.0.status", "succeeded")
        .equals("operationRuns.0.ticket", "TKT-700");

    app.get("/superadmin/tenants/maju-jaya")
        .acting_as(&plain)
        .await
        .assert_inertia()
        .has_count("operations", 0)
        .has_count("operationRuns", 0);

    Ok(())
}

#[laravel::test]
async fn history_never_shows_another_tenants_runs(app: Application) -> laravel::Result<()> {
    hrms().await?;
    let mine = tenant_named("maju-jaya").await?;
    let theirs = tenant_named("sentosa").await?;
    let operator = operator().await?;
    let _http = ok();
    app.post(runs_of(&theirs))
        .acting_as(&operator)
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

    app.get("/superadmin/tenants/maju-jaya")
        .acting_as(&both)
        .await
        .assert_inertia()
        .has_count("operationRuns", 0);
    app.get("/superadmin/tenants/sentosa")
        .acting_as(&both)
        .await
        .assert_inertia()
        .has_count("operationRuns", 1);
    let _ = mine;

    Ok(())
}

#[laravel::test]
async fn a_revoked_support_role_can_no_longer_run_an_operation(app: Application) -> laravel::Result<()> {
    hrms().await?;
    let tenant = tenant_named("maju-jaya").await?;
    let operator = operator().await?;
    let http = ok();

    app.command(&format!("support:revoke {}", operator.email))
        .await
        .assert_successful();

    // Asked by a session that still has the old person in hand, the order itself looks again.
    app.post(runs_of(&tenant))
        .acting_as(&operator)
        .with_session(proof())
        .json(body())
        .await
        .assert_status(403);
    // And asked by the person as the database has them now, the page is not there.
    let now = User::find_or_fail(operator.id).await?;
    app.post(runs_of(&tenant))
        .acting_as(&now)
        .with_session(proof())
        .json(body())
        .await
        .assert_not_found();
    assert_eq!(SupportOperation::query().count().await?, 0);
    http.assert_nothing_sent();

    Ok(())
}

#[laravel::test]
async fn no_token_or_credential_is_in_any_prop(app: Application) -> laravel::Result<()> {
    hrms().await?;
    let tenant = tenant_named("maju-jaya").await?;
    let operator = operator().await?;
    let _http = ok();
    app.post(runs_of(&tenant))
        .acting_as(&operator)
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
    let run = SupportOperation::query().first_or_fail().await?;

    let page = app.get("/superadmin/tenants/maju-jaya").acting_as(&both).await;
    let text = page.text();
    let shown = app
        .get(format!("/superadmin/support-operations/{}", run.id))
        .acting_as(&operator)
        .await
        .text();

    for text in [text, shown] {
        assert!(!text.contains("eyJ"), "a token is in the page");
        assert!(!text.contains(&run.jti), "the name of the token is in the page");
        for word in ["secret_hash", "client_secret", "Bearer ", "password"] {
            assert!(!text.contains(word), "{word}");
        }
    }

    Ok(())
}
