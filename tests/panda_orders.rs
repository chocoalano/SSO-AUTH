use app::actions::panda_licenses::{self, Details};
use app::actions::panda_orders::{self, Purchase, Resolution};
use app::actions::{panda_refunds, panda_terms};
use app::mail::PandaNotice;
use app::models::{
    BankAccount, Edition, InvoiceStatus, OrderKind, PandaLicense, PandaOrder, PandaRefund, PandaTerms, Review, User,
};
use laravel::http::client::{self, Request};
use laravel::mail;
use laravel::model::update;
use laravel::testing::prelude::*;
use laravel::time::{Dates, Timestamp, ToSpan};
use serde_json::{Value, json};

/// Tenants aren't charged for anything here: selling licenses must not need that.
fn sandbox() -> laravel::foundation::ApplicationBuilder {
    app::testing::configure()
        .with_env("PAYMENT_PROVIDER", "midtrans")
        .with_env("MIDTRANS_SERVER_KEY", "SB-Mid-server-test")
        .with_env("MIDTRANS_MERCHANT", "G123456789")
}

fn selling() -> Application {
    sandbox().create()
}

/// Without the database, which tests only refresh in their own environment.
fn on_the_production_server() -> Application {
    app::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("APP_ENV", "production")
        .with_env("TENANCY_SHARED_PASSWORD", app::testing::SHARED_PASSWORD)
        .with_env("PAYMENT_PROVIDER", "midtrans")
        .with_env("MIDTRANS_IS_PRODUCTION", "false")
        .with_env("MIDTRANS_SERVER_KEY", "SB-Mid-server-test")
        .create()
}

fn real_money() -> laravel::foundation::ApplicationBuilder {
    sandbox()
        .with_env("MIDTRANS_IS_PRODUCTION", "true")
        .with_env("PANDA_SELLER_NAME", "PT Panda Maju")
        .with_env("PANDA_SELLER_ADDRESS", "Jl. Merdeka 1, Bandung")
        .with_env("PANDA_SELLER_EMAIL", "jual@panda.id")
        .with_env("PANDA_SELLER_PHONE", "022 123456")
}

fn selling_for_real() -> Application {
    real_money().with_env("PANDA_SALES_OPEN", "true").create()
}

fn before_opening() -> Application {
    real_money().create()
}

fn without_an_address() -> Application {
    real_money()
        .with_env("PANDA_SALES_OPEN", "true")
        .with_env("PANDA_SELLER_ADDRESS", "")
        .create()
}

async fn buyer() -> laravel::Result<User> {
    let user = User::factory().create().await?;

    User::find_or_fail(user.id).await
}

async fn terms() -> laravel::Result<PandaTerms> {
    panda_terms::current().await
}

fn wanted(edition: Edition, domain: Option<&str>, months: i64) -> Purchase {
    Purchase {
        edition,
        domain: domain.map(str::to_owned),
        name: "Toko Maju".to_owned(),
        months,
    }
}

fn status_answer(number: &str, amount: i64, transaction_status: &str) -> Value {
    json!({
        "status_code": "200",
        "order_id": number,
        "merchant_id": "G123456789",
        "gross_amount": format!("{amount}.00"),
        "transaction_status": transaction_status,
        "fraud_status": "accept",
        "payment_type": "bank_transfer",
    })
}

/// What Midtrans answers from now on, whichever order is asked about.
fn midtrans_says(order: &PandaOrder, transaction_status: &str) -> client::HttpFake {
    client::fake().with(
        "api.sandbox.midtrans.com/v2/*/status",
        status_answer(&order.number, order.amount, transaction_status),
    )
}

async fn hear(order: &PandaOrder, transaction_status: &str) -> laravel::Result<PandaOrder> {
    let _midtrans = midtrans_says(order, transaction_status);
    panda_orders::sync(order).await?;

    PandaOrder::find_or_fail(order.id).await
}

async fn license_of(order: &PandaOrder) -> laravel::Result<PandaLicense> {
    PandaLicense::find_or_fail(order.panda_license_id.expect("a license")).await
}

async fn bought(user: &User, edition: Edition, domain: &str, months: i64) -> laravel::Result<PandaLicense> {
    let order = panda_orders::purchase(user, wanted(edition, Some(domain), months), &terms().await?).await?;

    license_of(&hear(&order, "settlement").await?).await
}

fn at(moment: &str) -> Timestamp {
    moment.parse().expect("a moment")
}

#[test]
fn an_upgrade_costs_the_difference_for_the_time_left() {
    for (ends_at, amount) in [
        ("2027-01-16T00:00:00Z", 1_000_000),
        ("2027-01-03T00:00:00Z", 133_334),
        ("2027-01-02T12:00:00Z", 133_334),
        // A month is never more than a month, even one of 31 days that has just begun.
        ("2027-01-31T23:59:59Z", 2_000_000),
        ("2027-02-01T00:00:00Z", 2_000_000),
        ("2027-02-04T00:00:00Z", 2_200_000),
        ("2027-12-31T23:59:59Z", 24_000_000),
        ("2028-01-01T00:00:00Z", 24_000_000),
    ] {
        assert_eq!(
            panda_orders::upgrade_amount(at("2027-01-01T00:00:00Z"), at(ends_at)),
            amount,
            "{ends_at}"
        );
    }
}

#[laravel::test(app = selling)]
async fn the_sandbox_sells_with_play_money(_app: Application) {
    assert!(panda_orders::is_open());
}

#[laravel::test]
async fn nothing_is_sold_without_midtrans(_app: Application) -> laravel::Result<()> {
    assert!(!panda_orders::is_open());
    let order = panda_orders::purchase(&buyer().await?, wanted(Edition::Single, None, 1), &terms().await?).await;
    assert!(order.is_err());

    Ok(())
}

#[laravel::test(app = on_the_production_server)]
async fn play_money_buys_nothing_on_the_production_server(_app: Application) {
    assert!(!panda_orders::is_open());
}

#[laravel::test(app = selling_for_real)]
async fn real_sales_are_open_once_the_operator_says_so(_app: Application) {
    assert!(panda_orders::is_open());
}

#[laravel::test(app = before_opening)]
async fn real_sales_wait_for_the_operator(_app: Application) {
    assert!(!panda_orders::is_open());
}

#[laravel::test(app = without_an_address)]
async fn real_sales_need_the_seller_to_be_named(_app: Application) {
    assert!(!panda_orders::is_open());
}

#[laravel::test(app = selling)]
async fn paying_issues_the_license_to_the_buyer_once(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let mail = mail::fake();
    let user = buyer().await?;
    let order = panda_orders::purchase(&user, wanted(Edition::Saas, Some("toko.id"), 3), &terms().await?).await?;
    assert_eq!((order.amount, order.monthly_amount), (9_000_000, 3_000_000));
    assert!(order.sandbox);
    assert_eq!(PandaLicense::query().count().await?, 0);

    let _midtrans = midtrans_says(&order, "settlement");
    let notify = || {
        app.post("/api/payments/midtrans/notification")
            .json(json!({ "order_id": order.number }))
    };
    let (one, two) = tokio::join!(async { notify().await }, async { notify().await });
    one.assert_ok();
    two.assert_ok();
    notify().await.assert_ok();

    assert_eq!(PandaLicense::query().count().await?, 1);
    let order = PandaOrder::find_or_fail(order.id).await?;
    assert_eq!((order.status, order.review), (InvoiceStatus::Paid, None));
    assert_eq!(order.payment_type.as_deref(), Some("bank_transfer"));
    let license = license_of(&order).await?;
    assert_eq!(license.user_id, Some(user.id));
    assert_eq!(license.edition, Edition::Saas);
    assert_eq!(license.domain.as_deref(), Some("toko.id"));
    assert_eq!(license.holder_email, user.email);
    assert_eq!(license.ends_at, laravel::now().timestamp().plus(3_i64.months()));
    mail.assert_queued_times::<PandaNotice>(1);
    mail.assert_queued_where::<PandaNotice>(|sent| {
        sent.has_to(&user.email)
            && sent.subject() == "Pembayaran Panda Panel diterima"
            && sent.html().is_some_and(|html| !html.contains(&*license.key))
    });

    Ok(())
}

#[laravel::test(app = selling)]
async fn a_payment_that_does_not_match_is_kept_for_the_operator(_app: Application) -> laravel::Result<()> {
    for (amount, merchant) in [("1.00", "G123456789"), ("1000000.00", "G999999999")] {
        let mail = mail::fake();
        let user = buyer().await?;
        let order = panda_orders::purchase(&user, wanted(Edition::Single, None, 1), &terms().await?).await?;
        let mut answer = status_answer(&order.number, order.amount, "settlement");
        answer["gross_amount"] = json!(amount);
        answer["merchant_id"] = json!(merchant);
        {
            let _midtrans = client::fake().with("api.sandbox.midtrans.com/v2/*/status", answer);
            panda_orders::sync(&order).await?;
            panda_orders::sync(&order).await?;
        }

        let flagged = PandaOrder::find_or_fail(order.id).await?;
        assert_eq!(flagged.status, InvoiceStatus::Pending);
        assert_eq!(flagged.review, Some(Review::Mismatched));
        assert!(!panda_orders::is_payable(&flagged));
        mail.assert_queued_times::<PandaNotice>(1);

        // Once the setting that caused it is put right, the payment is applied after all.
        let settled = hear(&flagged, "settlement").await?;
        assert_eq!((settled.status, settled.review), (InvoiceStatus::Paid, None));
    }
    assert_eq!(PandaLicense::query().count().await?, 2);

    Ok(())
}

#[laravel::test(app = selling)]
async fn a_renewal_adds_months_and_asks_for_reminders_again(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let user = buyer().await?;
    let mut license = bought(&user, Edition::Single, "toko.id", 1).await?;
    let ends_at = license.ends_at;
    update!(license { reminded_days: Some(7) }).await?;

    let wrong = panda_orders::renew(&user, &license, Edition::Saas, 3, &terms().await?).await;
    assert!(wrong.is_err(), "the edition of a running license is fixed");
    let order = panda_orders::renew(&user, &license, Edition::Single, 3, &terms().await?).await?;
    assert_eq!((order.kind, order.amount), (OrderKind::Renewal, 3_000_000));
    hear(&order, "settlement").await?;

    let license = PandaLicense::find_or_fail(license.id).await?;
    assert_eq!(license.ends_at, ends_at.plus(3_i64.months()));
    assert_eq!(license.reminded_days, None);

    Ok(())
}

#[laravel::test(app = selling)]
async fn an_ended_license_can_be_renewed_as_the_other_edition(app: Application) -> laravel::Result<()> {
    let user = buyer().await?;
    let license = bought(&user, Edition::Single, "toko.id", 1).await?;
    app.travel(60.days());
    app.freeze_second();

    let order = panda_orders::renew(&user, &license, Edition::Saas, 1, &terms().await?).await?;
    assert_eq!(order.amount, 3_000_000);
    hear(&order, "settlement").await?;

    let license = PandaLicense::find_or_fail(license.id).await?;
    assert_eq!(license.edition, Edition::Saas);
    assert_eq!(license.ends_at, laravel::now().timestamp().plus(1_i64.months()));

    Ok(())
}

#[laravel::test(app = selling)]
async fn an_upgrade_keeps_the_key_and_the_end_date(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let user = buyer().await?;
    let license = bought(&user, Edition::Single, "toko.id", 12).await?;

    let order = panda_orders::upgrade(&user, &license, &terms().await?).await?;
    assert_eq!(
        (order.kind, order.amount, order.months),
        (OrderKind::Upgrade, 24_000_000, 0)
    );
    hear(&order, "settlement").await?;

    let upgraded = PandaLicense::find_or_fail(license.id).await?;
    assert_eq!(upgraded.edition, Edition::Saas);
    assert_eq!(upgraded.ends_at, license.ends_at);
    assert_eq!(upgraded.key_hash, license.key_hash);
    assert!(panda_orders::upgrade(&user, &upgraded, &terms().await?).await.is_err());

    Ok(())
}

#[laravel::test(app = selling)]
async fn an_upgrade_needs_two_days_left(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let user = buyer().await?;
    let mut license = bought(&user, Edition::Single, "toko.id", 1).await?;

    for (left, offered) in [(2.days(), true), (47.hours(), false), ((-1).hours(), false)] {
        update!(license {
            ends_at: laravel::now().plus(left).timestamp()
        })
        .await?;
        assert_eq!(panda_orders::upgrade_offer(&license).is_some(), offered);
        assert_eq!(
            panda_orders::upgrade(&user, &license, &terms().await?).await.is_ok(),
            offered
        );
    }

    Ok(())
}

/// Orders an upgrade for the last days, adds a year at the price of Single, then pays the upgrade.
#[laravel::test(app = selling)]
async fn a_cheap_upgrade_does_not_cover_time_added_later(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let user = buyer().await?;
    let mut license = bought(&user, Edition::Single, "toko.id", 1).await?;
    update!(license {
        ends_at: laravel::now().plus(3.days()).timestamp()
    })
    .await?;
    let upgrade = panda_orders::upgrade(&user, &license, &terms().await?).await?;
    let renewal = panda_orders::renew(&user, &license, Edition::Single, 12, &terms().await?).await?;
    hear(&renewal, "settlement").await?;

    let upgrade = hear(&upgrade, "settlement").await?;

    assert_eq!(
        (upgrade.status, upgrade.review),
        (InvoiceStatus::Paid, Some(Review::Changed))
    );
    assert_eq!(PandaLicense::find_or_fail(license.id).await?.edition, Edition::Single);

    Ok(())
}

#[laravel::test(app = selling)]
async fn time_priced_for_single_is_not_added_to_saas(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let user = buyer().await?;
    let license = bought(&user, Edition::Single, "toko.id", 1).await?;
    let renewal = panda_orders::renew(&user, &license, Edition::Single, 12, &terms().await?).await?;
    let upgrade = panda_orders::upgrade(&user, &license, &terms().await?).await?;
    hear(&upgrade, "settlement").await?;

    let renewal = hear(&renewal, "settlement").await?;

    assert_eq!(renewal.review, Some(Review::Changed));
    let license = PandaLicense::find_or_fail(license.id).await?;
    assert_eq!(license.edition, Edition::Saas);
    assert_eq!(license.ends_at, laravel::now().timestamp().plus(1_i64.months()));

    Ok(())
}

#[laravel::test(app = selling)]
async fn nothing_is_added_to_a_license_that_is_ending(_app: Application) -> laravel::Result<()> {
    let user = buyer().await?;
    let account = BankAccount {
        bank: "BCA".to_owned(),
        number: "1234567890".to_owned(),
        holder: "Budi".to_owned(),
    };
    let revoked = bought(&user, Edition::Single, "satu.id", 1).await?;
    let refunded = bought(&user, Edition::Single, "dua.id", 1).await?;
    let first = panda_orders::renew(&user, &revoked, Edition::Single, 1, &terms().await?).await?;
    let second = panda_orders::renew(&user, &refunded, Edition::Single, 1, &terms().await?).await?;
    panda_licenses::revoke(revoked.clone()).await?;
    panda_refunds::request(&user, &refunded, &account, None).await?;
    assert_eq!(
        PandaOrder::find_or_fail(second.id).await?.status,
        InvoiceStatus::Expired
    );

    assert_eq!(hear(&first, "settlement").await?.review, Some(Review::Revoked));
    assert_eq!(hear(&second, "settlement").await?.review, Some(Review::Refunding));
    for license in [&revoked, &refunded] {
        assert_eq!(PandaLicense::find_or_fail(license.id).await?.ends_at, license.ends_at);
        assert!(
            panda_orders::renew(&user, license, Edition::Single, 1, &terms().await?)
                .await
                .is_err()
        );
    }

    Ok(())
}

#[laravel::test(app = selling)]
async fn a_domain_is_not_paid_for_twice(_app: Application) -> laravel::Result<()> {
    let user = buyer().await?;
    let first = panda_orders::purchase(&user, wanted(Edition::Single, Some("toko.id"), 1), &terms().await?).await?;
    let second = panda_orders::purchase(&user, wanted(Edition::Single, Some("toko.id"), 3), &terms().await?).await?;
    assert_eq!(PandaOrder::find_or_fail(first.id).await?.status, InvoiceStatus::Expired);

    // Both are paid all the same, from two tabs.
    assert_eq!(hear(&first, "settlement").await?.review, None);
    let second = hear(&second, "settlement").await?;
    assert_eq!(
        (second.status, second.review),
        (InvoiceStatus::Paid, Some(Review::Duplicate))
    );
    assert_eq!(PandaLicense::query().count().await?, 1);

    let under = wanted(Edition::Single, Some("admin.toko.id"), 1);
    assert!(panda_orders::purchase(&user, under, &terms().await?).await.is_err());
    let other = wanted(Edition::Single, Some("lain.id"), 1);
    assert!(panda_orders::purchase(&user, other, &terms().await?).await.is_ok());
    let same = wanted(Edition::Single, Some("toko.id"), 1);
    assert!(
        panda_orders::purchase(&buyer().await?, same, &terms().await?)
            .await
            .is_ok()
    );

    Ok(())
}

#[laravel::test(app = selling)]
async fn asking_twice_gives_the_same_order_and_a_change_replaces_it(app: Application) -> laravel::Result<()> {
    let user = buyer().await?;
    let license = bought(&user, Edition::Single, "toko.id", 1).await?;
    let first = panda_orders::renew(&user, &license, Edition::Single, 1, &terms().await?).await?;
    let again = panda_orders::renew(&user, &license, Edition::Single, 1, &terms().await?).await?;
    assert_eq!(again.id, first.id);

    let http = client::fake()
        .with(
            "app.sandbox.midtrans.com/snap/v1/transactions/*/cancel",
            client::response()
                .status(400)
                .json(json!({ "error_messages": ["Transaction is on progress"] })),
        )
        .with(
            "app.sandbox.midtrans.com/snap/v1/transactions",
            json!({ "redirect_url": "https://app.sandbox.midtrans.com/snap/v4/redirection/tok-1" }),
        )
        .with("api.sandbox.midtrans.com/v2/*/expire", json!({ "status_code": "407" }));
    panda_orders::payment_page(first.clone()).await?;
    let changed = panda_orders::renew(&user, &license, Edition::Single, 3, &terms().await?).await?;

    assert_ne!(changed.id, first.id);
    assert_eq!(PandaOrder::find_or_fail(first.id).await?.status, InvoiceStatus::Expired);
    http.assert_sent(|request: &Request| request.url().ends_with("/snap/v1/transactions/tok-1/cancel"));
    http.assert_sent(|request: &Request| request.url().ends_with(&format!("/v2/{}/expire", first.number)));

    // Too close to its end to hand out again.
    app.travel(23.hours());
    app.travel(1.minute());
    let later = panda_orders::renew(&user, &license, Edition::Single, 3, &terms().await?).await?;
    assert_ne!(later.id, changed.id);

    Ok(())
}

#[laravel::test(app = selling)]
async fn an_upgrade_priced_for_another_end_date_is_not_handed_out_again(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let user = buyer().await?;
    let mut license = bought(&user, Edition::Single, "toko.id", 1).await?;
    update!(license {
        ends_at: laravel::now().plus(10.days()).minus(2.hours()).timestamp()
    })
    .await?;
    let first = panda_orders::upgrade(&user, &license, &terms().await?).await?;
    let later = license.ends_at.plus(1.hour());
    update!(license { ends_at: later }).await?;

    let second = panda_orders::upgrade(&user, &license, &terms().await?).await?;

    assert_eq!(second.amount, first.amount);
    assert_ne!(second.id, first.id);
    assert_eq!(hear(&second, "settlement").await?.review, None);

    Ok(())
}

#[laravel::test(app = selling)]
async fn the_payment_page_closes_when_the_order_does(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let user = buyer().await?;
    let order = panda_orders::purchase(&user, wanted(Edition::Single, None, 1), &terms().await?).await?;
    app.travel(10.hours());
    let http = client::fake().with(
        "app.sandbox.midtrans.com/snap/v1/transactions",
        json!({ "redirect_url": "https://app.sandbox.midtrans.com/snap/v4/redirection/tok-1" }),
    );

    let page = panda_orders::payment_page(order.clone()).await?;

    assert_eq!(page, "https://app.sandbox.midtrans.com/snap/v4/redirection/tok-1");
    let started = laravel::now()
        .in_tz("Asia/Jakarta")?
        .format("%Y-%m-%d %H:%M:%S +0700")
        .to_string();
    http.assert_sent(|request: &Request| {
        let body: Value = request.json().unwrap_or_default();
        body["transaction_details"] == json!({ "order_id": order.number, "gross_amount": 1_000_000 })
            && body["expiry"] == json!({ "start_time": started, "unit": "minutes", "duration": 14 * 60 })
            && body["page_expiry"] == json!({ "unit": "minutes", "duration": 14 * 60 })
    });

    let order = PandaOrder::find_or_fail(order.id).await?;
    app.travel(14.hours());
    assert!(panda_orders::payment_page(order).await.is_err());

    Ok(())
}

#[laravel::test(app = selling)]
async fn a_payment_nobody_told_us_about_is_found(app: Application) -> laravel::Result<()> {
    let user = buyer().await?;
    let mut paid = panda_orders::purchase(&user, wanted(Edition::Single, Some("a.id"), 1), &terms().await?).await?;
    let mut closed = panda_orders::purchase(&user, wanted(Edition::Single, Some("b.id"), 1), &terms().await?).await?;
    let unopened = panda_orders::purchase(&user, wanted(Edition::Single, Some("c.id"), 1), &terms().await?).await?;
    let page = || Some("https://app.sandbox.midtrans.com/snap/v4/redirection/tok".to_owned());
    update!(paid { redirect_url: page() }).await?;
    update!(closed {
        redirect_url: page(),
        status: InvoiceStatus::Expired
    })
    .await?;
    app.travel(25.hours());

    let _midtrans = midtrans_says(&paid, "settlement");
    app.command("panda:sync-orders").await.assert_successful();

    for (order, status) in [
        (&paid, InvoiceStatus::Paid),
        (&closed, InvoiceStatus::Paid),
        (&unopened, InvoiceStatus::Expired),
    ] {
        assert_eq!(PandaOrder::find_or_fail(order.id).await?.status, status);
    }
    assert_eq!(PandaLicense::query().count().await?, 2);

    Ok(())
}

#[laravel::test(app = selling)]
async fn money_that_goes_back_is_left_to_the_operator(_app: Application) -> laravel::Result<()> {
    let user = buyer().await?;
    // The last is a card payment that was cancelled before it was settled.
    for (index, (said, status)) in [
        ("refund", InvoiceStatus::Refunded),
        ("chargeback", InvoiceStatus::Refunded),
        ("partial_refund", InvoiceStatus::Paid),
        ("cancel", InvoiceStatus::Refunded),
    ]
    .into_iter()
    .enumerate()
    {
        let domain = format!("toko{index}.id");
        let order = panda_orders::purchase(&user, wanted(Edition::Single, Some(&domain), 1), &terms().await?).await?;
        let order = hear(&order, "settlement").await?;

        let order = hear(&order, said).await?;

        assert_eq!((order.status, order.review), (status, Some(Review::Reversed)), "{said}");
        assert_eq!(license_of(&order).await?.revoked_at, None);
        let handled = panda_orders::resolve(&order, Resolution::Handled, None).await?;
        assert_eq!((handled.status, handled.review), (status, None));
        assert!(
            panda_orders::resolve(&order, Resolution::Handled, None).await.is_err(),
            "already done"
        );
    }

    Ok(())
}

#[laravel::test(app = selling)]
async fn a_part_that_goes_back_is_no_longer_owed(_app: Application) -> laravel::Result<()> {
    let user = buyer().await?;
    let order = panda_orders::purchase(&user, wanted(Edition::Single, Some("toko.id"), 1), &terms().await?).await?;
    let returned = async |so_far: &str| {
        let mut answer = status_answer(&order.number, order.amount, "partial_refund");
        answer["refund_amount"] = json!(so_far);
        let _midtrans = client::fake().with("api.sandbox.midtrans.com/v2/*/status", answer);
        panda_orders::sync(&order).await?;

        PandaOrder::find_or_fail(order.id).await
    };

    // The first we hear of the payment at all, which still bought a license.
    let first = returned("250000.00").await?;
    assert_eq!(
        (first.status, first.review),
        (InvoiceStatus::Paid, Some(Review::Reversed))
    );
    let license = license_of(&first).await?;
    let offer = panda_refunds::offer(&user, &license).await?.expect("an offer");
    assert_eq!(offer.amount, 750_000);

    panda_orders::resolve(&first, Resolution::Handled, None).await?;
    assert_eq!(returned("250000.00").await?.review, None, "nothing new");
    let more = returned("400000.00").await?;
    assert_eq!((more.review, more.kept()), (Some(Review::Reversed), 600_000));
    let all = returned("1000000.00").await?;
    assert_eq!(all.status, InvoiceStatus::Refunded);

    Ok(())
}

#[laravel::test(app = selling)]
async fn money_the_operator_sends_back_needs_no_second_look(_app: Application) -> laravel::Result<()> {
    let user = buyer().await?;
    let order = panda_orders::purchase(&user, wanted(Edition::Single, Some("toko.id"), 1), &terms().await?).await?;
    let order = hear(&order, "settlement").await?;
    let account = BankAccount {
        bank: "BCA".to_owned(),
        number: "1234567890".to_owned(),
        holder: "Budi".to_owned(),
    };
    let refund = panda_refunds::request(&user, &license_of(&order).await?, &account, None).await?;
    panda_refunds::begin(&refund).await?;

    // Returned through Midtrans' dashboard, which tells us before the operator does.
    let order = hear(&order, "refund").await?;
    assert_eq!((order.status, order.open_review()), (InvoiceStatus::Refunded, None));

    panda_refunds::complete(&refund, None).await?;
    assert_eq!(PandaOrder::find_or_fail(order.id).await?.review, None);
    assert_eq!(PandaRefund::find_or_fail(refund.id).await?.amount, Some(1_000_000));

    // Or even before the operator began, which must not leave the request stuck.
    let other = panda_orders::purchase(&buyer().await?, wanted(Edition::Single, None, 1), &terms().await?).await?;
    let other = hear(&other, "settlement").await?;
    let owner = User::find_or_fail(other.user_id.expect("a buyer")).await?;
    let refund = panda_refunds::request(&owner, &license_of(&other).await?, &account, None).await?;
    hear(&other, "refund").await?;
    panda_refunds::begin(&refund).await?;
    panda_refunds::complete(&refund, None).await?;
    assert!(license_of(&other).await?.revoked_at.is_some());

    Ok(())
}

#[laravel::test(app = selling)]
async fn the_operator_settles_what_did_not_fit(_app: Application) -> laravel::Result<()> {
    let user = buyer().await?;
    let theirs = |email: &str| Details {
        edition: Edition::Single,
        name: "Toko Maju".to_owned(),
        email: email.to_owned(),
        domain: None,
    };
    let (license, _) = panda_licenses::issue(theirs(&user.email.to_uppercase()), 1).await?;
    let (elsewhere, _) = panda_licenses::issue(theirs("orang@lain.id"), 1).await?;
    let mismatched = async || -> laravel::Result<PandaOrder> {
        let mut order = panda_orders::purchase(&user, wanted(Edition::Single, None, 1), &terms().await?).await?;
        update!(order {
            review: Some(Review::Mismatched)
        })
        .await?;

        Ok(order)
    };

    let returned = mismatched().await?;
    panda_orders::resolve(&returned, Resolution::Returned, None).await?;
    let handled = mismatched().await?;
    for nowhere in [None, Some(elsewhere.id), Some(999)] {
        assert!(
            panda_orders::resolve(&handled, Resolution::Handled, nowhere)
                .await
                .is_err(),
            "{nowhere:?}"
        );
    }
    panda_orders::resolve(&handled, Resolution::Handled, Some(license.id)).await?;

    // Hearing of the same payment again must not issue anything.
    for (order, status) in [(returned, InvoiceStatus::Refunded), (handled, InvoiceStatus::Paid)] {
        let order = hear(&order, "settlement").await?;
        assert_eq!((order.status, order.review), (status, None));
    }
    assert_eq!(PandaLicense::query().count().await?, 2);
    // What they paid is on their license, so they can ask for it back there.
    panda_licenses::claim(&user).await?;
    let offer = panda_refunds::offer(&user, &license).await?.expect("an offer");
    assert_eq!(offer.amount, 1_000_000);
    assert!(offer.by_right_until.is_some());

    Ok(())
}

#[laravel::test(app = selling_for_real)]
async fn an_order_made_with_play_money_stays_out_of_real_sales(_app: Application) -> laravel::Result<()> {
    let user = buyer().await?;
    let mut order = panda_orders::purchase(&user, wanted(Edition::Single, None, 1), &terms().await?).await?;
    assert!(!order.sandbox);
    update!(order { sandbox: true }).await?;
    let http = client::fake();

    panda_orders::sync(&order).await?;

    assert!(!panda_orders::is_payable(&order));
    http.assert_nothing_sent();

    Ok(())
}

#[laravel::test(app = selling)]
async fn an_order_keeps_the_terms_it_was_made_under(_app: Application) -> laravel::Result<()> {
    let old = terms().await?;
    assert_eq!(terms().await?.id, old.id);
    assert!(old.body.contains("Rp 1.000.000") && old.body.contains("Rp 3.000.000"));
    let user = buyer().await?;
    let mut order = panda_orders::purchase(&user, wanted(Edition::Single, Some("toko.id"), 1), &old).await?;
    let earlier = laravel::model::create!(PandaTerms {
        hash: "lama",
        body: "<p>Syarat versi lama.</p>"
    })
    .await?;
    update!(order {
        panda_terms_id: earlier.id,
        buyer_name: "<b>Toko</b>"
    })
    .await?;

    let contract = panda_terms::contract(&order).await?;

    assert!(contract.contains("<p>Syarat versi lama.</p>"));
    assert!(!contract.contains("Rp 3.000.000"));
    assert!(contract.contains("&lt;b&gt;Toko"));
    assert!(contract.contains(&order.number));
    assert!(contract.contains("Lisensi Single, 1 bulan"));

    Ok(())
}

#[laravel::test(app = selling_for_real)]
async fn the_terms_name_the_seller(_app: Application) -> laravel::Result<()> {
    let body = terms().await?.body;
    for told in ["PT Panda Maju", "Jl. Merdeka 1, Bandung", "jual@panda.id", "022 123456"] {
        assert!(body.contains(told), "{told}");
    }

    Ok(())
}

#[laravel::test(app = selling)]
async fn a_license_from_the_operator_can_be_renewed_too(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let user = buyer().await?;
    let details = Details {
        edition: Edition::Single,
        name: "Toko Maju".to_owned(),
        email: user.email.clone(),
        domain: Some("toko.id".to_owned()),
    };
    let (license, _) = panda_licenses::issue(details, 1).await?;

    let order = panda_orders::renew(&user, &license, Edition::Single, 6, &terms().await?).await?;
    hear(&order, "settlement").await?;

    assert_eq!(
        PandaLicense::find_or_fail(license.id).await?.ends_at,
        license.ends_at.plus(6_i64.months())
    );

    Ok(())
}
