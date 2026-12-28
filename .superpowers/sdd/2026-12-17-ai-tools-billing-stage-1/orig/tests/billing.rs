use app::actions::{billing, tenants};
use app::models::{Invoice, InvoiceStatus, Role, Subscription, Tenant, User};
use laravel::http::client;
use laravel::model::update;
use laravel::testing::prelude::*;
use laravel::time::{Dates, ToSpan};
use serde_json::Value;

fn charging() -> Application {
    app::testing::configure()
        .with_env("BILLING_PAYMENTS_ENABLED", "true")
        .with_env("PAYMENT_PROVIDER", "midtrans")
        .with_env("MIDTRANS_SERVER_KEY", "SB-Mid-server-test")
        .with_env("MIDTRANS_MERCHANT", "G123456789")
        .create()
}

async fn owner_with_tenant() -> laravel::Result<(User, Tenant)> {
    let user = User::factory().create().await?;
    let tenant = tenants::create(&user, "PT Maju Jaya", "maju-jaya").await?;

    Ok((user, tenant))
}

/// HRMS at 100.000 a month, with a three month invoice for it.
async fn invoiced() -> laravel::Result<(User, Tenant, Invoice)> {
    let (user, tenant) = owner_with_tenant().await?;
    billing::set_price("HRMS", 100_000).await?;
    let invoice = billing::invoice(&tenant, &user, Some("HRMS"), 3).await?;

    Ok((user, tenant, invoice))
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

async fn paid_until(tenant: &Tenant) -> laravel::Result<Option<Subscription>> {
    Subscription::first_where(Subscription::tenant_id.eq(tenant.id) & Subscription::app_code.eq("HRMS")).await
}

async fn can_sign_in_to_hrms(user: &User) -> laravel::Result<bool> {
    Ok(!tenants::granting(user.id, "HRMS").await?.is_empty())
}

#[laravel::test]
async fn with_payments_off_a_priced_application_costs_nothing(app: Application) -> laravel::Result<()> {
    let (user, tenant) = owner_with_tenant().await?;
    billing::set_price("HRMS", 100_000).await?;

    app.post("/t/maju-jaya/apps/hrms")
        .acting_as(&user)
        .await
        .assert_redirect_to("/t/maju-jaya/apps");

    app.assert_database_has("tenant_applications", json!({ "tenant_id": tenant.id }))
        .await;
    assert!(can_sign_in_to_hrms(&user).await?);

    Ok(())
}

#[laravel::test(app = charging)]
async fn a_priced_application_cannot_be_activated_without_paying(app: Application) -> laravel::Result<()> {
    let (user, _) = owner_with_tenant().await?;
    billing::set_price("HRMS", 100_000).await?;

    app.post("/t/maju-jaya/apps/hrms")
        .acting_as(&user)
        .await
        .assert_invalid(&["application"]);
    // A free application can't be a way around its paid prerequisite.
    app.post("/t/maju-jaya/apps/gams")
        .acting_as(&user)
        .await
        .assert_invalid(&["application"]);

    app.assert_database_count("tenant_applications", 0).await;
    app.get("/t/maju-jaya/apps/gams/install-plan")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("plan.0.price", 100_000)
        .equals("owed", 100_000)
        .equals("plan.1.price", Value::Null);

    Ok(())
}

#[laravel::test(app = charging)]
async fn free_applications_still_activate_directly(app: Application) -> laravel::Result<()> {
    let (user, _) = owner_with_tenant().await?;

    app.post("/t/maju-jaya/apps/hrms")
        .acting_as(&user)
        .await
        .assert_redirect_to("/t/maju-jaya/apps");

    assert!(can_sign_in_to_hrms(&user).await?);

    Ok(())
}

#[laravel::test(app = charging)]
async fn the_owner_gets_one_invoice_for_what_is_owed(app: Application) -> laravel::Result<()> {
    let (user, _) = owner_with_tenant().await?;
    billing::set_price("HRMS", 100_000).await?;
    billing::set_price("FATMS", 250_000).await?;

    for _ in 0..2 {
        app.post("/t/maju-jaya/billing/invoices")
            .acting_as(&user)
            .form([("app", "FATMS"), ("months", "3")])
            .await
            .assert_redirect();
    }

    app.assert_database_count("invoices", 1).await;
    let invoice = Invoice::query().first().await?.unwrap();
    assert!(invoice.number.starts_with("ACME-SUITE-"), "{}", invoice.number);
    app.assert_database_has("invoices", json!({ "amount": 1_050_000, "status": "pending" }))
        .await;
    app.assert_database_count("invoice_lines", 2).await;

    app.post("/t/maju-jaya/billing/invoices")
        .acting_as(&user)
        .form([("app", "FATMS"), ("months", "5")])
        .await
        .assert_invalid(&["months"]);

    Ok(())
}

#[laravel::test(app = charging)]
async fn paying_sends_the_owner_to_midtrans_once_per_invoice(app: Application) -> laravel::Result<()> {
    let (user, _, invoice) = invoiced().await?;
    let http = client::fake().with(
        "app.sandbox.midtrans.com/snap/v1/transactions",
        client::response()
            .status(201)
            .json(json!({ "token": "t", "redirect_url": "https://app.sandbox.midtrans.com/snap/v2/vtweb/t" })),
    );
    let path = format!("/t/maju-jaya/billing/invoices/{}/payment", invoice.number);

    for _ in 0..2 {
        app.post(&path)
            .acting_as(&user)
            .await
            .assert_redirect_to("https://app.sandbox.midtrans.com/snap/v2/vtweb/t");
    }

    http.assert_sent_count(1);
    http.assert_sent(|request| {
        let body = request.data();

        request.has_header("authorization", "Basic U0ItTWlkLXNlcnZlci10ZXN0Og==")
            && body["transaction_details"]["order_id"] == invoice.number.as_str()
            && body["transaction_details"]["gross_amount"] == 300_000
            && body["item_details"][0]["price"] == 100_000
            && body["item_details"][0]["quantity"] == 3
    });

    Ok(())
}

#[laravel::test(app = charging)]
async fn a_settled_payment_extends_the_subscription_and_activates_once(app: Application) -> laravel::Result<()> {
    let (user, tenant, invoice) = invoiced().await?;
    let _http = midtrans_says(&invoice, "settlement").await;

    notify(&app, &invoice).await;
    notify(&app, &invoice).await;

    let ends = paid_until(&tenant).await?.unwrap().ends_at;
    assert!(ends > laravel::now().plus(85.days()).timestamp());
    assert!(ends < laravel::now().plus(95.days()).timestamp());
    assert_eq!(Invoice::find_or_fail(invoice.id).await?.status, InvoiceStatus::Paid);
    assert!(can_sign_in_to_hrms(&user).await?);
    app.assert_database_has("audit_events", json!({ "action": "invoice_paid" }))
        .await;

    Ok(())
}

#[laravel::test(app = charging)]
async fn a_notification_is_only_a_hint(app: Application) -> laravel::Result<()> {
    let (_, tenant, invoice) = invoiced().await?;
    let _http = midtrans_says(&invoice, "pending").await;

    // The body claims settlement; Midtrans itself does not.
    notify(&app, &invoice).await;

    assert!(paid_until(&tenant).await?.is_none());
    assert_eq!(Invoice::find_or_fail(invoice.id).await?.status, InvoiceStatus::Pending);

    Ok(())
}

#[laravel::test(app = charging)]
async fn a_payment_of_another_amount_or_merchant_is_ignored(app: Application) -> laravel::Result<()> {
    let (_, tenant, invoice) = invoiced().await?;

    for (amount, merchant) in [("1000.00", "G123456789"), ("300000.00", "G000000000")] {
        let _http = client::fake().with(
            "api.sandbox.midtrans.com/v2/*/status",
            json!({
                "status_code": "200",
                "gross_amount": amount,
                "merchant_id": merchant,
                "transaction_status": "settlement",
            }),
        );
        notify(&app, &invoice).await;
    }

    assert!(paid_until(&tenant).await?.is_none());

    Ok(())
}

#[laravel::test(app = charging)]
async fn the_owner_can_ask_for_the_status_and_an_abandoned_invoice_expires(app: Application) -> laravel::Result<()> {
    let (user, _, mut invoice) = invoiced().await?;
    let _http = client::fake().with(
        "api.sandbox.midtrans.com/v2/*/status",
        json!({ "status_code": "404", "status_message": "Transaction doesn't exist." }),
    );
    let path = format!("/t/maju-jaya/billing/invoices/{}/status", invoice.number);

    app.post(&path).acting_as(&user).await.assert_redirect();
    assert_eq!(Invoice::find_or_fail(invoice.id).await?.status, InvoiceStatus::Pending);

    update!(invoice {
        created_at: laravel::now().minus(25.hours())
    })
    .await?;
    app.post(&path).acting_as(&user).await.assert_redirect();
    assert_eq!(Invoice::find_or_fail(invoice.id).await?.status, InvoiceStatus::Expired);

    Ok(())
}

#[laravel::test(app = charging)]
async fn a_lapsed_subscription_closes_the_application_after_the_grace_period(app: Application) -> laravel::Result<()> {
    let (user, tenant, invoice) = invoiced().await?;
    let _http = midtrans_says(&invoice, "settlement").await;
    notify(&app, &invoice).await;
    let mut subscription = paid_until(&tenant).await?.unwrap();

    update!(subscription {
        ends_at: laravel::now().minus(6.days())
    })
    .await?;
    assert!(can_sign_in_to_hrms(&user).await?);

    update!(subscription {
        ends_at: laravel::now().minus(8.days())
    })
    .await?;
    assert!(!can_sign_in_to_hrms(&user).await?);
    // Nothing is taken away: the application is still there once it is paid again.
    app.assert_database_has(
        "tenant_applications",
        json!({ "tenant_id": tenant.id, "disabled_at": null }),
    )
    .await;

    Ok(())
}

#[laravel::test(app = charging)]
async fn renewing_early_adds_to_the_time_already_paid(app: Application) -> laravel::Result<()> {
    let (user, tenant, invoice) = invoiced().await?;
    let first = midtrans_says(&invoice, "settlement").await;
    notify(&app, &invoice).await;
    drop(first);

    app.post("/t/maju-jaya/billing/invoices")
        .acting_as(&user)
        .form([("months", "1")])
        .await
        .assert_redirect();
    let renewal = Invoice::first_where(Invoice::status.eq(InvoiceStatus::Pending))
        .await?
        .unwrap();
    assert_eq!(renewal.amount, 100_000);
    let _http = midtrans_says(&renewal, "settlement").await;
    notify(&app, &renewal).await;

    let ends = paid_until(&tenant).await?.unwrap().ends_at;
    assert!(ends > laravel::now().plus(115.days()).timestamp());

    Ok(())
}

#[laravel::test(app = charging)]
async fn pricing_an_application_in_use_gives_its_users_the_grace_period(_app: Application) -> laravel::Result<()> {
    let (user, tenant) = owner_with_tenant().await?;
    tenants::activate(&tenant, "HRMS").await?;

    billing::set_price("HRMS", 100_000).await?;

    assert!(can_sign_in_to_hrms(&user).await?);
    assert!(paid_until(&tenant).await?.unwrap().ends_at <= laravel::now().timestamp());

    Ok(())
}

#[laravel::test(app = charging)]
async fn billing_belongs_to_the_managers_of_that_tenant(app: Application) -> laravel::Result<()> {
    let (_, tenant, invoice) = invoiced().await?;
    let member = User::factory().create().await?;
    tenants::accept(tenants::invite(&tenant, &member.email, Role::Member).await?, &member).await?;
    let outsider = User::factory().create().await?;
    tenants::create(&outsider, "PT Lain", "lain").await?;

    app.get("/t/maju-jaya/billing")
        .acting_as(&member)
        .await
        .assert_forbidden();
    app.get("/t/maju-jaya/billing")
        .acting_as(&outsider)
        .await
        .assert_not_found();
    app.get(format!("/t/lain/billing/invoices/{}", invoice.number))
        .acting_as(&outsider)
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test(app = charging)]
async fn the_overview_warns_the_owner_before_a_subscription_ends(app: Application) -> laravel::Result<()> {
    let (user, _, invoice) = invoiced().await?;
    let _midtrans = midtrans_says(&invoice, "settlement").await;
    notify(&app, &invoice).await;

    app.get("/t/maju-jaya")
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("expiring", 0);

    app.travel(87.days());
    app.get("/t/maju-jaya")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("expiring.0.app", "HRMS")
        .equals("expiring.0.state", "ending");

    Ok(())
}
