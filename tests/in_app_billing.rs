use app::actions::access::{self, Level};
use app::actions::billing::Standing;
use app::actions::{applications, billing, catalog, oauth, oidc, tenants};
use app::jobs::{Notice, NotifyApplication};
use app::models::{Group, Invoice, OauthClient, OauthToken, Role, Tenant, User};
use app::support::catalog::Catalog;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use laravel::http::client;
use laravel::model::update;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::{Dates, Timestamp, ToSpan};

const CALLBACK: &str = "http://localhost:4001/callback";

fn charging() -> Application {
    app::testing::configure()
        .with_env("BILLING_PAYMENTS_ENABLED", "true")
        .with_env("PAYMENT_PROVIDER", "midtrans")
        .with_env("MIDTRANS_SERVER_KEY", "SB-Mid-server-test")
        .with_env("MIDTRANS_MERCHANT", "G123456789")
        .create()
}

/// AITOOLS in the catalogue, switched on by a tenant, with a confidential client that has a billing page.
struct Aitools {
    tenant: Tenant,
    owner: User,
    client: OauthClient,
    basic: String,
}

async fn offer_aitools() -> laravel::Result<()> {
    catalog::add(
        "AITOOLS",
        catalog::Details {
            area: "AI Tools".to_owned(),
            summary: "Asisten AI".to_owned(),
            group: Group::Operasional,
            requires: Vec::new(),
        },
    )
    .await?;

    Ok(())
}

/// A confidential client of AITOOLS without a billing page, and its `Basic` credentials.
async fn plain_client() -> laravel::Result<(OauthClient, String)> {
    let (client, secret) = oauth::register_client("AI Tools", &[CALLBACK.to_owned()], None, true).await?;
    let client = oauth::link_to_application(client, "AITOOLS", None).await?;
    let credentials = format!("{}:{}", client.client_id, secret.expect("a secret"));

    Ok((client, format!("Basic {}", STANDARD.encode(credentials))))
}

async fn aitools() -> laravel::Result<Aitools> {
    offer_aitools().await?;
    let owner = User::factory().create().await?;
    let tenant = tenants::create(&owner, "PT Maju Jaya", "maju-jaya").await?;
    tenants::activate(&tenant, "AITOOLS").await?;
    let (client, basic) = plain_client().await?;
    let client = oauth::set_billing_page(client, true).await?;

    Ok(Aitools {
        tenant,
        owner,
        client,
        basic,
    })
}

#[laravel::test(app = charging)]
async fn a_price_for_an_app_with_a_billing_page_needs_a_quota(app: Application) -> laravel::Result<()> {
    aitools().await?;

    assert!(billing::set_terms("AITOOLS", 150_000, None).await.is_err());
    billing::set_terms("AITOOLS", 150_000, Some(10_000)).await?;
    // A new price keeps the quota it already had.
    billing::set_terms("AITOOLS", 175_000, None).await?;

    app.assert_database_has(
        "app_prices",
        json!({ "app_code": "AITOOLS", "monthly_amount": 175_000, "monthly_credits": 10_000 }),
    )
    .await;
    // An application without a billing page needs no quota.
    billing::set_price("HRMS", 100_000).await?;

    Ok(())
}

#[laravel::test(app = charging)]
async fn a_billing_page_cannot_be_marked_on_a_client_that_cannot_hold_one(_app: Application) -> laravel::Result<()> {
    offer_aitools().await?;
    let (public, _) = oauth::register_client("SPA", &[CALLBACK.to_owned()], None, false).await?;
    let public = oauth::link_to_application(public, "AITOOLS", None).await?;
    let (unlinked, _) = oauth::register_client("Wiki", &[CALLBACK.to_owned()], None, true).await?;
    let (plain, _) = plain_client().await?;

    assert!(!plain.billing_page);
    assert!(oauth::set_billing_page(public, true).await.is_err());
    assert!(oauth::set_billing_page(unlinked, true).await.is_err());
    billing::set_price("AITOOLS", 150_000).await?;
    assert!(oauth::set_billing_page(plain.clone(), true).await.is_err());
    billing::set_terms("AITOOLS", 150_000, Some(10_000)).await?;
    assert!(oauth::set_billing_page(plain, true).await?.billing_page);

    Ok(())
}

/// Its renewal would bill the prerequisites too, and an application may only pay invoices that are
/// its own alone.
#[laravel::test(app = charging)]
async fn a_billing_page_is_refused_for_an_application_with_prerequisites(_app: Application) -> laravel::Result<()> {
    catalog::add(
        "BOTS",
        catalog::Details {
            area: "Bot".to_owned(),
            summary: "Bot percakapan".to_owned(),
            group: Group::Operasional,
            requires: vec!["HRMS".to_owned()],
        },
    )
    .await?;
    let (client, _) = oauth::register_client("Bots", &[CALLBACK.to_owned()], None, true).await?;
    let client = oauth::link_to_application(client, "BOTS", None).await?;

    assert!(oauth::set_billing_page(client, true).await.is_err());

    Ok(())
}

/// Someone invited into the tenant, holding this level of the application there.
async fn person(a: &Aitools, role: Role, level: Level) -> laravel::Result<User> {
    let user = User::factory().create().await?;
    tenants::accept(tenants::invite(&a.tenant, &user.email, role).await?, &user).await?;
    access::set(a.tenant.id, user.id, "AITOOLS", level).await?;

    Ok(user)
}

/// Priced, and the grace period that starts with it already over.
async fn lapse(app: &Application) -> laravel::Result<()> {
    billing::set_terms("AITOOLS", 150_000, Some(10_000)).await?;
    app.travel(8.days());

    Ok(())
}

async fn userinfo(app: &Application, client: &OauthClient, user: &User) -> laravel::Result<TestResponse> {
    let token = oauth::issue_tokens(client.id, user.id).await?.access_token;

    Ok(app
        .get("/api/oauth/userinfo")
        .header("authorization", format!("Bearer {token}"))
        .await)
}

#[laravel::test(app = charging)]
async fn paid_up_owners_may_pay_and_members_may_not(app: Application) -> laravel::Result<()> {
    let a = aitools().await?;
    let member = person(&a, Role::Member, Level::User).await?;

    userinfo(&app, &a.client, &a.owner).await?.assert_ok().assert_json_path(
        "tenants.0.permissions",
        json!(["aitools.access", "aitools.billing", "aitools.manage"]),
    );
    userinfo(&app, &a.client, &member)
        .await?
        .assert_ok()
        .assert_json_path("tenants.0.permissions", json!(["aitools.access"]));

    Ok(())
}

#[laravel::test(app = charging)]
async fn after_the_grace_period_only_an_owner_gets_in_and_only_to_pay(app: Application) -> laravel::Result<()> {
    let a = aitools().await?;
    let member = person(&a, Role::Member, Level::User).await?;
    lapse(&app).await?;

    userinfo(&app, &a.client, &a.owner)
        .await?
        .assert_ok()
        .assert_json_path("tenants.0.permissions", json!(["aitools.billing"]))
        // What they are does not change with what they owe.
        .assert_json_path("tenants.0.app_role", "admin");
    userinfo(&app, &a.client, &member)
        .await?
        .assert_status(401)
        .assert_json_path("error", "invalid_token");

    Ok(())
}

#[laravel::test(app = charging)]
async fn an_app_without_a_billing_page_closes_to_everyone(app: Application) -> laravel::Result<()> {
    let a = aitools().await?;
    let (plain, _) = plain_client().await?;
    lapse(&app).await?;

    assert!(!oauth::is_open_to(&plain, a.owner.id).await?);
    assert!(oauth::is_open_to(&a.client, a.owner.id).await?);

    Ok(())
}

#[laravel::test(app = charging)]
async fn the_scheduled_close_keeps_the_owner_signed_in(app: Application) -> laravel::Result<()> {
    let a = aitools().await?;
    let member = person(&a, Role::Member, Level::User).await?;
    oauth::issue_tokens(a.client.id, a.owner.id).await?;
    oauth::issue_tokens(a.client.id, member.id).await?;
    lapse(&app).await?;

    applications::close_lost_access().await?;

    let open = async |user: &User| {
        OauthToken::query()
            .filter(OauthToken::user_id.eq(user.id) & OauthToken::revoked_at.is_null())
            .count()
            .await
    };
    assert_eq!(open(&a.owner).await?, 1);
    assert_eq!(open(&member).await?, 0);

    Ok(())
}

#[laravel::test(app = charging)]
async fn userinfo_says_whether_the_account_has_two_step_verification(app: Application) -> laravel::Result<()> {
    let a = aitools().await?;

    userinfo(&app, &a.client, &a.owner)
        .await?
        .assert_json_path("two_factor", false);

    let mut owner = User::find_or_fail(a.owner.id).await?;
    update!(owner {
        two_factor_confirmed_at: laravel::now()
    })
    .await?;

    userinfo(&app, &a.client, &owner)
        .await?
        .assert_json_path("two_factor", true);

    Ok(())
}

async fn midtrans_says(invoice: &Invoice, transaction_status: &str) -> client::HttpFake {
    client::fake().with(
        "api.sandbox.midtrans.com/v2/*/status",
        json!({
            "status_code": "200",
            "order_id": invoice.number,
            "merchant_id": "G123456789",
            "gross_amount": format!("{}.00", invoice.amount),
            "transaction_status": transaction_status,
            "fraud_status": "accept",
            "payment_type": "bank_transfer",
        }),
    )
}

async fn notify(app: &Application, invoice: &Invoice) {
    app.post("/api/payments/midtrans/notification")
        .json(json!({ "order_id": invoice.number, "transaction_status": "settlement" }))
        .await
        .assert_ok();
}

async fn paid(app: &Application, a: &Aitools, months: i64) -> laravel::Result<()> {
    let invoice = billing::renewal_invoice(&a.tenant, &a.owner, "AITOOLS", months).await?;
    let _midtrans = midtrans_says(&invoice, "settlement").await;
    notify(app, &invoice).await;

    Ok(())
}

async fn standing(a: &Aitools) -> laravel::Result<billing::Status> {
    let apps = Catalog::load().await?;

    billing::status(a.tenant.id, apps.find("AITOOLS").expect("in the catalogue")).await
}

fn now() -> Timestamp {
    laravel::now().timestamp()
}

#[laravel::test(app = charging)]
async fn a_free_app_has_no_quota(_app: Application) -> laravel::Result<()> {
    let a = aitools().await?;

    let status = standing(&a).await?;
    assert_eq!(status.status, Standing::Free);
    assert!(status.quota.is_none() && status.ends_at.is_none() && status.monthly_amount.is_none());

    Ok(())
}

#[laravel::test(app = charging)]
async fn pricing_an_app_in_use_starts_an_unpaid_grace(app: Application) -> laravel::Result<()> {
    let a = aitools().await?;
    billing::set_terms("AITOOLS", 150_000, Some(10_000)).await?;

    let status = standing(&a).await?;
    assert_eq!(status.status, Standing::Grace);
    assert!(status.quota.is_none());

    app.travel(8.days());
    assert_eq!(standing(&a).await?.status, Standing::Lapsed);

    Ok(())
}

#[laravel::test(app = charging)]
async fn paying_opens_a_window_that_moves_each_month(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let a = aitools().await?;
    billing::set_terms("AITOOLS", 150_000, Some(10_000)).await?;
    let start = now();
    paid(&app, &a, 3).await?;

    let status = standing(&a).await?;
    let quota = status.quota.expect("a paid subscription has a quota");
    assert_eq!(status.status, Standing::Active);
    assert_eq!((quota.credits, quota.starts_at), (10_000, start));
    assert_eq!(quota.ends_at, start.plus(1.month()));

    app.travel(32.days());
    let next = standing(&a).await?.quota.expect("still paid");
    assert_eq!(next.starts_at, start.plus(1.month()));

    Ok(())
}

#[laravel::test(app = charging)]
async fn a_later_price_keeps_what_was_bought(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let a = aitools().await?;
    billing::set_terms("AITOOLS", 150_000, Some(10_000)).await?;
    let start = now();
    paid(&app, &a, 3).await?;
    billing::set_terms("AITOOLS", 150_000, Some(5_000)).await?;

    assert_eq!(standing(&a).await?.quota.expect("paid").credits, 10_000);

    paid(&app, &a, 1).await?;
    app.travel_to(start.plus(3.months()).plus(1.day()));
    assert_eq!(standing(&a).await?.quota.expect("paid").credits, 5_000);

    Ok(())
}

#[laravel::test(app = charging)]
async fn grace_keeps_the_last_window(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let a = aitools().await?;
    billing::set_terms("AITOOLS", 150_000, Some(10_000)).await?;
    let start = now();
    paid(&app, &a, 1).await?;

    app.travel(33.days());
    let status = standing(&a).await?;
    assert_eq!(status.status, Standing::Grace);
    assert_eq!(status.quota.expect("the last window").starts_at, start);

    Ok(())
}

#[laravel::test(app = charging)]
async fn a_repeated_notification_records_one_period(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let a = aitools().await?;
    billing::set_terms("AITOOLS", 150_000, Some(10_000)).await?;
    let invoice = billing::renewal_invoice(&a.tenant, &a.owner, "AITOOLS", 1).await?;
    let _midtrans = midtrans_says(&invoice, "settlement").await;

    notify(&app, &invoice).await;
    notify(&app, &invoice).await;

    app.assert_database_count("subscription_periods", 1).await;
    assert_eq!(standing(&a).await?.ends_at, Some(now().plus(1.month())));

    Ok(())
}

#[laravel::test(app = charging)]
async fn month_end_anchors_neither_repeat_nor_skip_a_window(app: Application) -> laravel::Result<()> {
    let last_of_january: Timestamp = "2027-01-31T05:00:00Z".parse().expect("a time");
    app.travel_to(last_of_january);
    app.freeze_second();
    let a = aitools().await?;
    billing::set_terms("AITOOLS", 150_000, Some(10_000)).await?;
    paid(&app, &a, 3).await?;

    let mut starts: Vec<Timestamp> = Vec::new();
    for _ in 0..89 {
        let quota = standing(&a).await?.quota.expect("paid for these days");
        assert!(quota.starts_at <= now() && now() < quota.ends_at);
        if starts.last() != Some(&quota.starts_at) {
            assert!(starts.last().is_none_or(|last| *last < quota.starts_at));
            starts.push(quota.starts_at);
        }
        app.travel(1.day());
    }
    assert_eq!(starts.len(), 3);

    Ok(())
}

fn subscription_of(tenant: &Tenant) -> String {
    format!("/api/tenants/{}/subscription", tenant.public_id)
}

#[laravel::test(app = charging)]
async fn an_app_reads_its_subscription(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let a = aitools().await?;
    billing::set_terms("AITOOLS", 150_000, Some(10_000)).await?;
    let start = now();
    paid(&app, &a, 1).await?;
    let end = start.plus(1.month()).as_second();

    app.get(subscription_of(&a.tenant))
        .header("authorization", &a.basic)
        .await
        .assert_ok()
        .assert_header("cache-control", "no-store")
        .assert_json_path("status", "active")
        .assert_json_path("ends_at", end)
        .assert_json_path("grace_ends_at", end + 7 * 24 * 60 * 60)
        .assert_json_path("monthly_amount", 150_000)
        .assert_json_path("quota.credits", 10_000)
        .assert_json_path("quota.starts_at", start.as_second())
        .assert_json_path("quota.ends_at", end);

    Ok(())
}

#[laravel::test(app = charging)]
async fn only_the_applications_own_secret_may_ask(app: Application) -> laravel::Result<()> {
    let a = aitools().await?;
    let wrong = format!("Basic {}", STANDARD.encode(format!("{}:salah", a.client.client_id)));
    let (unlinked, secret) = oauth::register_client("Wiki", &[CALLBACK.to_owned()], None, true).await?;
    let secret = secret.expect("a secret");
    let unlinked = format!("Basic {}", STANDARD.encode(format!("{}:{secret}", unlinked.client_id)));

    for credentials in [wrong, unlinked, "Bearer apa-saja".to_owned()] {
        app.get(subscription_of(&a.tenant))
            .header("authorization", &credentials)
            .await
            .assert_status(401)
            .assert_json_path("error", "invalid_client");
    }
    app.get(subscription_of(&a.tenant)).await.assert_status(401);

    Ok(())
}

/// An application that cannot show the bills itself still has to know whether it is paid for.
#[laravel::test(app = charging)]
async fn an_app_with_prerequisites_reads_its_status_but_not_the_bills(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let tenant = tenants::create(&owner, "PT Maju Jaya", "maju-jaya").await?;
    tenants::activate(&tenant, "FATMS").await?;
    let (client, secret) = oauth::register_client("Keuangan", &[CALLBACK.to_owned()], None, true).await?;
    oauth::link_to_application(client.clone(), "FATMS", None).await?;
    let secret = secret.expect("a secret");
    let basic = format!("Basic {}", STANDARD.encode(format!("{}:{secret}", client.client_id)));

    app.get(subscription_of(&tenant))
        .header("authorization", &basic)
        .await
        .assert_ok()
        .assert_json_path("status", "free");

    billing::set_price("FATMS", 150_000).await?;
    app.get(subscription_of(&tenant))
        .header("authorization", &basic)
        .await
        .assert_ok()
        .assert_json_path("status", "grace")
        .assert_json_path("monthly_amount", 150_000);

    app.travel(8.days());
    app.get(subscription_of(&tenant))
        .header("authorization", &basic)
        .await
        .assert_ok()
        .assert_json_path("status", "lapsed");

    app.post(format!("/api/tenants/{}/invoices/list", tenant.public_id))
        .header("authorization", &basic)
        .json(json!({ "actor_token": "apa-saja" }))
        .await
        .assert_status(401)
        .assert_json_path("error", "invalid_client");

    Ok(())
}

#[laravel::test(app = charging)]
async fn another_organisation_is_not_readable(app: Application) -> laravel::Result<()> {
    let a = aitools().await?;
    let outsider = User::factory().create().await?;
    let other = tenants::create(&outsider, "PT Lain", "lain").await?;

    for path in [
        subscription_of(&other),
        "/api/tenants/00000000-0000-0000-0000-000000000000/subscription".to_owned(),
        "/api/tenants/bukan-uuid/subscription".to_owned(),
    ] {
        app.get(path)
            .header("authorization", &a.basic)
            .await
            .assert_status(403)
            .assert_json_path("error", "application_unavailable");
    }

    Ok(())
}

async fn token(client: &OauthClient, user: &User) -> laravel::Result<String> {
    Ok(oauth::issue_tokens(client.id, user.id).await?.access_token)
}

impl Aitools {
    async fn post(&self, app: &Application, path: &str, body: serde_json::Value) -> TestResponse {
        app.post(format!("/api/tenants/{}/{path}", self.tenant.public_id))
            .header("authorization", &self.basic)
            .json(body)
            .await
    }
}

#[laravel::test(app = charging)]
async fn an_owner_renews_from_the_application(app: Application) -> laravel::Result<()> {
    let a = aitools().await?;
    billing::set_terms("AITOOLS", 150_000, Some(10_000)).await?;
    let owner = token(&a.client, &a.owner).await?;

    a.post(&app, "invoices", json!({ "actor_token": owner, "months": 3 }))
        .await
        .assert_status(201)
        .assert_json_path("status", "pending")
        .assert_json_path("months", 3)
        .assert_json_path("amount", 450_000)
        .assert_json_path("lines.0.app", "AITOOLS")
        .assert_json_path("lines.0.monthly_amount", 150_000);
    let invoice = Invoice::query().first().await?.expect("an invoice");

    a.post(&app, "invoices/list", json!({ "actor_token": owner }))
        .await
        .assert_ok()
        .assert_json_path("invoices.0.number", invoice.number.clone());

    a.post(&app, "invoices", json!({ "actor_token": owner, "months": 3 }))
        .await
        .assert_status(201)
        .assert_json_path("number", invoice.number.clone());
    app.assert_database_count("invoices", 1).await;

    Ok(())
}

#[laravel::test(app = charging)]
async fn only_the_owners_own_token_for_this_client_may_bill(app: Application) -> laravel::Result<()> {
    let a = aitools().await?;
    billing::set_terms("AITOOLS", 150_000, Some(10_000)).await?;
    let member = person(&a, Role::Member, Level::User).await?;
    let member = token(&a.client, &member).await?;
    let (plain, _) = plain_client().await?;
    let elsewhere = token(&plain, &a.owner).await?;

    for path in ["invoices", "invoices/list"] {
        a.post(&app, path, json!({ "actor_token": member, "months": 1 }))
            .await
            .assert_status(403)
            .assert_json_path("error", "actor_not_allowed");
        for stranger in [json!(elsewhere), json!("bukan-token"), serde_json::Value::Null] {
            a.post(&app, path, json!({ "actor_token": stranger, "months": 1 }))
                .await
                .assert_status(401)
                .assert_json_path("error", "invalid_actor");
        }
    }
    app.assert_database_count("invoices", 0).await;

    Ok(())
}

#[laravel::test(app = charging)]
async fn a_lapsed_owner_can_still_be_billed(app: Application) -> laravel::Result<()> {
    let a = aitools().await?;
    lapse(&app).await?;
    let owner = token(&a.client, &a.owner).await?;

    a.post(&app, "invoices", json!({ "actor_token": owner, "months": 1 }))
        .await
        .assert_status(201);

    Ok(())
}

#[laravel::test(app = charging)]
async fn months_outside_the_choices_are_refused(app: Application) -> laravel::Result<()> {
    let a = aitools().await?;
    billing::set_terms("AITOOLS", 150_000, Some(10_000)).await?;
    let owner = token(&a.client, &a.owner).await?;

    a.post(&app, "invoices", json!({ "actor_token": owner, "months": 2 }))
        .await
        .assert_status(422);
    app.assert_database_count("invoices", 0).await;

    Ok(())
}

#[laravel::test(app = charging)]
async fn a_combined_invoice_is_not_listed(app: Application) -> laravel::Result<()> {
    let a = aitools().await?;
    tenants::activate(&a.tenant, "hrms").await?;
    billing::set_terms("AITOOLS", 150_000, Some(10_000)).await?;
    billing::set_price("HRMS", 100_000).await?;
    billing::invoice(&a.tenant, &a.owner, None, 1).await?;
    let owner = token(&a.client, &a.owner).await?;

    a.post(&app, "invoices/list", json!({ "actor_token": owner }))
        .await
        .assert_ok()
        .assert_json_path("invoices", json!([]));

    Ok(())
}

const RETURN: &str = "http://localhost:4001/tagihan";

async fn midtrans_opens() -> client::HttpFake {
    client::fake().with(
        "app.sandbox.midtrans.com/snap/v1/transactions",
        client::response()
            .status(201)
            .json(json!({ "token": "t", "redirect_url": "https://app.sandbox.midtrans.com/snap/v2/vtweb/t" })),
    )
}

/// An unpaid invoice made through the application, and the owner's token.
async fn owed_invoice(app: &Application, a: &Aitools) -> laravel::Result<(Invoice, String)> {
    billing::set_terms("AITOOLS", 150_000, Some(10_000)).await?;
    let owner = token(&a.client, &a.owner).await?;
    a.post(app, "invoices", json!({ "actor_token": owner, "months": 1 }))
        .await
        .assert_status(201);

    Ok((Invoice::query().first().await?.expect("an invoice"), owner))
}

#[laravel::test(app = charging)]
async fn paying_returns_the_customer_to_the_application(app: Application) -> laravel::Result<()> {
    let a = aitools().await?;
    let (invoice, owner) = owed_invoice(&app, &a).await?;
    let http = midtrans_opens().await;

    a.post(
        &app,
        &format!("invoices/{}/payment", invoice.number),
        json!({ "actor_token": owner, "return_url": RETURN }),
    )
    .await
    .assert_ok()
    .assert_json_path("url", "https://app.sandbox.midtrans.com/snap/v2/vtweb/t");

    http.assert_sent(|request| request.data()["callbacks"]["finish"] == RETURN);
    app.assert_database_has("invoices", json!({ "number": invoice.number, "return_url": RETURN }))
        .await;

    Ok(())
}

#[laravel::test(app = charging)]
async fn a_return_address_elsewhere_is_refused(app: Application) -> laravel::Result<()> {
    let a = aitools().await?;
    let (invoice, owner) = owed_invoice(&app, &a).await?;
    let http = midtrans_opens().await;

    for elsewhere in [
        "https://jahat.example/",
        "http://localhost:4001.jahat.example/",
        "http://localhost:4002/",
        "https://localhost:4001/",
        "javascript:alert(1)",
        "/tagihan",
    ] {
        a.post(
            &app,
            &format!("invoices/{}/payment", invoice.number),
            json!({ "actor_token": owner, "return_url": elsewhere }),
        )
        .await
        .assert_status(422);
    }
    http.assert_sent_count(0);

    Ok(())
}

#[laravel::test(app = charging)]
async fn checking_the_status_settles_a_paid_invoice(app: Application) -> laravel::Result<()> {
    let a = aitools().await?;
    let (invoice, owner) = owed_invoice(&app, &a).await?;
    let _midtrans = midtrans_says(&invoice, "settlement").await;

    a.post(
        &app,
        &format!("invoices/{}/status", invoice.number),
        json!({ "actor_token": owner }),
    )
    .await
    .assert_ok()
    .assert_json_path("status", "paid")
    .assert_json_path("number", invoice.number.clone());
    assert_eq!(standing(&a).await?.status, Standing::Active);

    Ok(())
}

#[laravel::test(app = charging)]
async fn an_invoice_that_is_not_this_tenants_or_this_apps_is_not_found(app: Application) -> laravel::Result<()> {
    let a = aitools().await?;
    // Switched on while it is still free, so that renewing everything covers two applications.
    tenants::activate(&a.tenant, "hrms").await?;
    let (_, owner) = owed_invoice(&app, &a).await?;
    let stranger = User::factory().create().await?;
    let other = tenants::create(&stranger, "PT Lain", "lain").await?;
    tenants::activate(&other, "hrms").await?;
    billing::set_price("HRMS", 100_000).await?;
    let theirs = billing::renewal_invoice(&other, &stranger, "HRMS", 1).await?;
    let other_app = billing::renewal_invoice(&a.tenant, &a.owner, "HRMS", 1).await?;
    let combined = billing::invoice(&a.tenant, &a.owner, None, 1).await?;
    assert_eq!(billing::lines_of(&combined).await?.len(), 2);
    let http = midtrans_opens().await;

    for number in [
        &theirs.number,
        &other_app.number,
        &combined.number,
        &"TIDAK-ADA".to_owned(),
    ] {
        for (path, body) in [
            ("payment", json!({ "actor_token": owner, "return_url": RETURN })),
            ("status", json!({ "actor_token": owner })),
        ] {
            a.post(&app, &format!("invoices/{number}/{path}"), body)
                .await
                .assert_status(404)
                .assert_json_path("error", "not_found");
        }
    }
    http.assert_sent_count(0);

    Ok(())
}

const SECRET: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";

async fn superadmin() -> laravel::Result<User> {
    let user = User::factory().with_two_factor(SECRET).superadmin().create().await?;

    User::find_or_fail(user.id).await
}

/// A change made in the operator's panel, having just proved who they are.
async fn operate(app: &Application, admin: &User, method: &str, path: &str, body: serde_json::Value) -> TestResponse {
    let request = match method {
        "post" => app.post(path),
        _ => app.put(path),
    };

    request
        .acting_as(admin)
        .with_session(json!({ "auth_time": now().as_second() }))
        .json(body)
        .await
}

fn client_form(confidential: bool, billing_page: bool) -> serde_json::Value {
    json!({
        "name": "AI Tools",
        "redirect_uris": CALLBACK,
        "app_code": "AITOOLS",
        "confidential": confidential,
        "billing_page": billing_page,
        "reason": "halaman tagihan",
    })
}

#[laravel::test(app = charging)]
async fn the_operator_marks_a_client_and_sets_its_quota(app: Application) -> laravel::Result<()> {
    offer_aitools().await?;
    let admin = superadmin().await?;

    operate(&app, &admin, "post", "/superadmin/clients", client_form(true, true))
        .await
        .assert_redirect();
    let client = OauthClient::query().first().await?.expect("registered");
    assert!(client.billing_page);
    app.get(format!("/superadmin/clients/{}", client.id))
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals("client.billingPage", true);

    let price = "/superadmin/applications/AITOOLS/price";
    operate(
        &app,
        &admin,
        "put",
        price,
        json!({ "amount": 150_000, "reason": "tarif awal" }),
    )
    .await
    .assert_invalid(&["monthly_credits"]);
    operate(
        &app,
        &admin,
        "put",
        price,
        json!({ "amount": 150_000, "monthly_credits": 10_000, "reason": "tarif awal" }),
    )
    .await
    .assert_redirect();
    app.assert_database_has(
        "app_prices",
        json!({ "app_code": "AITOOLS", "monthly_credits": 10_000 }),
    )
    .await;

    let last = Catalog::load().await?.all().len() - 1;
    app.get("/superadmin/applications")
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals(&format!("applications.{last}.credits"), 10_000);

    Ok(())
}

#[laravel::test(app = charging)]
async fn the_panel_refuses_a_billing_page_on_a_public_client(app: Application) -> laravel::Result<()> {
    offer_aitools().await?;
    let admin = superadmin().await?;

    operate(&app, &admin, "post", "/superadmin/clients", client_form(false, true))
        .await
        .assert_invalid(&["billing_page"]);
    app.assert_database_count("oauth_clients", 0).await;

    Ok(())
}

#[laravel::test(app = charging)]
async fn taking_the_billing_page_away_signs_out_a_lapsed_owner(app: Application) -> laravel::Result<()> {
    let a = aitools().await?;
    let admin = superadmin().await?;
    lapse(&app).await?;
    token(&a.client, &a.owner).await?;

    operate(
        &app,
        &admin,
        "put",
        &format!("/superadmin/clients/{}", a.client.id),
        client_form(true, false),
    )
    .await
    .assert_redirect();

    let open = OauthToken::query()
        .filter(OauthToken::user_id.eq(a.owner.id) & OauthToken::revoked_at.is_null())
        .count()
        .await?;
    assert_eq!(open, 0);

    Ok(())
}

#[laravel::test(app = charging)]
async fn revenue_is_split_by_application(app: Application) -> laravel::Result<()> {
    let a = aitools().await?;
    let admin = superadmin().await?;
    billing::set_terms("AITOOLS", 150_000, Some(10_000)).await?;
    paid(&app, &a, 3).await?;

    app.get("/superadmin/billing")
        .acting_as(&admin)
        .await
        .assert_inertia()
        .has_count("revenueByApp", 1)
        .equals("revenueByApp.0.app", "AITOOLS")
        .equals("revenueByApp.0.amount", 450_000);

    Ok(())
}

#[laravel::test(app = charging)]
async fn a_return_address_too_long_to_keep_is_refused_before_a_page_is_opened(app: Application) -> laravel::Result<()> {
    let a = aitools().await?;
    let (invoice, owner) = owed_invoice(&app, &a).await?;
    let http = midtrans_opens().await;
    let payment = format!("invoices/{}/payment", invoice.number);
    let long = format!("{RETURN}?dari={}", "a".repeat(1_100));

    a.post(&app, &payment, json!({ "actor_token": owner, "return_url": long }))
        .await
        .assert_status(422);
    http.assert_sent_count(0);
    // The invoice still has its one payment page to give.
    a.post(&app, &payment, json!({ "actor_token": owner, "return_url": RETURN }))
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test(app = charging)]
async fn a_lapsed_owners_access_notice_carries_the_billing_pass_only(app: Application) -> laravel::Result<()> {
    let a = aitools().await?;
    oauth::set_notification_uris(a.client.clone(), None, Some("http://localhost:4001/events")).await?;
    lapse(&app).await?;
    let http = client::fake();

    app.job(NotifyApplication {
        oauth_client_id: a.client.id,
        subject: a.owner.public_id.to_string(),
        notice: Notice::AccessChanged,
    })
    .await
    .assert_succeeded();

    let token = String::from_utf8(http.sent()[0].body().to_vec())?;
    let claims = oidc::read_own(&token).await?.expect("signed by ESAS");
    assert_eq!(
        claims["events"]["urn:esas:event:access-changed"]["tenants"][0]["permissions"],
        json!(["aitools.billing"])
    );

    Ok(())
}

/// Paid before the application had a quota: once it has one, the time paid for carries it.
#[laravel::test(app = charging)]
async fn time_paid_for_before_the_quota_existed_gets_the_prices_quota(app: Application) -> laravel::Result<()> {
    let mut a = aitools().await?;
    a.client = oauth::set_billing_page(a.client, false).await?;
    billing::set_price("AITOOLS", 150_000).await?;
    paid(&app, &a, 3).await?;
    billing::set_terms("AITOOLS", 150_000, Some(10_000)).await?;

    let quota = standing(&a).await?.quota.expect("a quota for a paid month");
    assert_eq!(quota.credits, 10_000);

    Ok(())
}

#[laravel::test(app = charging)]
async fn a_prerequisite_cannot_be_given_to_an_application_with_a_billing_page(
    _app: Application,
) -> laravel::Result<()> {
    offer_aitools().await?;
    let (client, _) = plain_client().await?;
    oauth::set_billing_page(client, true).await?;
    let aitools = Catalog::load().await?.find("AITOOLS").cloned().expect("offered");

    let changed = catalog::change(
        aitools,
        catalog::Details {
            area: "AI Tools".to_owned(),
            summary: "Asisten AI".to_owned(),
            group: Group::Operasional,
            requires: vec!["HRMS".to_owned()],
        },
    )
    .await;

    assert!(changed.is_err());

    Ok(())
}

#[laravel::test(app = charging)]
async fn the_console_registers_nothing_when_a_billing_page_is_refused(app: Application) -> laravel::Result<()> {
    catalog::add(
        "BOTS",
        catalog::Details {
            area: "Bot".to_owned(),
            summary: "Bot percakapan".to_owned(),
            group: Group::Operasional,
            requires: vec!["HRMS".to_owned()],
        },
    )
    .await?;

    app.command("sso:client Bots --redirect http://localhost:4001/callback --app bots --billing-page")
        .await
        .assert_failed();
    app.assert_database_count("oauth_clients", 0).await;

    Ok(())
}
