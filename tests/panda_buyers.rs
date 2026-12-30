use app::actions::panda_licenses::{self, Details};
use app::actions::panda_orders::{self, Purchase};
use app::actions::{account_lifecycle, panda_refunds, panda_terms};
use app::mail::{PandaNotice, SecurityNotice};
use app::models::{BankAccount, Edition, InvoiceStatus, PandaLicense, PandaOrder, User};
use laravel::http::client;
use laravel::mail;
use laravel::model::update;
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use serde_json::json;

fn selling() -> Application {
    app::testing::configure()
        .with_env("PAYMENT_PROVIDER", "midtrans")
        .with_env("MIDTRANS_SERVER_KEY", "SB-Mid-server-test")
        .create()
}

async fn person() -> laravel::Result<User> {
    let user = User::factory().create().await?;

    User::find_or_fail(user.id).await
}

fn details(email: &str, domain: Option<&str>) -> Details {
    Details {
        edition: Edition::Single,
        name: "Toko Maju".to_owned(),
        email: email.to_owned(),
        domain: domain.map(str::to_owned),
    }
}

async fn owned(user: &User, domain: Option<&str>, months: i64) -> laravel::Result<(PandaLicense, String)> {
    let (license, key) = panda_licenses::issue(details(&user.email, domain), months).await?;
    panda_licenses::claim(user).await?;

    Ok((PandaLicense::find_or_fail(license.id).await?, key))
}

async fn again(license: &PandaLicense) -> laravel::Result<PandaLicense> {
    PandaLicense::find_or_fail(license.id).await
}

#[laravel::test]
async fn a_license_from_the_operator_reaches_its_holder(_app: Application) -> laravel::Result<()> {
    let user = person().await?;
    let (license, _) = panda_licenses::issue(details(&user.email.to_uppercase(), None), 1).await?;
    let (other, _) = panda_licenses::issue(details("orang@lain.id", None), 1).await?;

    panda_licenses::claim(&user).await?;

    assert_eq!(again(&license).await?.user_id, Some(user.id));
    assert_eq!(again(&other).await?.user_id, None);

    // Another change leaves it theirs; a new holder gets it instead.
    let license = panda_licenses::change(again(&license).await?, details(&user.email, Some("toko.id"))).await?;
    assert_eq!(license.user_id, Some(user.id));
    let license = panda_licenses::change(license, details("baru@toko.id", Some("toko.id"))).await?;
    assert_eq!(license.user_id, None);
    panda_licenses::claim(&user).await?;
    assert_eq!(again(&license).await?.user_id, None);

    Ok(())
}

#[laravel::test]
async fn an_unproven_address_claims_nothing(_app: Application) -> laravel::Result<()> {
    let user = User::factory().unverified().create().await?;
    let user = User::find_or_fail(user.id).await?;
    let (license, _) = panda_licenses::issue(details(&user.email, None), 1).await?;

    panda_licenses::claim(&user).await?;

    assert_eq!(again(&license).await?.user_id, None);

    Ok(())
}

#[laravel::test]
async fn a_mistyped_domain_can_be_put_right_at_once(_app: Application) -> laravel::Result<()> {
    let user = person().await?;
    let (license, key) = owned(&user, None, 1).await?;
    // Asked before there was a domain, which says nothing about the one it gets.
    panda_licenses::check(&key, "toko.id", None).await?;

    for domain in ["tokoo.id", "toko.id", "tokko.id"] {
        assert_eq!(panda_licenses::movable_from(&again(&license).await?), None);
        panda_licenses::move_to(&license, domain.to_owned()).await?;
    }
    assert_eq!(again(&license).await?.domain.as_deref(), Some("tokko.id"));

    Ok(())
}

#[laravel::test]
async fn one_key_cannot_serve_two_sites_by_turns(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let user = person().await?;
    let (license, key) = owned(&user, Some("a.id"), 12).await?;
    let used_on = async |host: &str| panda_licenses::check(&key, host, None).await;
    used_on("a.id").await?;

    assert!(panda_licenses::move_to(&license, "b.id".to_owned()).await.is_err());
    app.travel(14.days());
    assert_eq!(panda_licenses::movable_from(&again(&license).await?), None);
    panda_licenses::move_to(&license, "b.id".to_owned()).await?;
    used_on("b.id").await?;

    app.travel(14.days());
    for back in ["a.id", "admin.a.id"] {
        assert!(
            panda_licenses::move_to(&license, back.to_owned()).await.is_err(),
            "{back}"
        );
    }
    app.travel(14.days());
    panda_licenses::move_to(&license, "a.id".to_owned()).await?;
    assert_eq!(again(&license).await?.domain.as_deref(), Some("a.id"));

    Ok(())
}

#[laravel::test]
async fn a_stop_at_an_unused_domain_does_not_hide_the_one_before(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let user = person().await?;
    let (license, key) = owned(&user, Some("a.id"), 12).await?;
    panda_licenses::check(&key, "a.id", None).await?;
    app.travel(14.days());
    for domain in ["kosong.id", "b.id"] {
        panda_licenses::move_to(&license, domain.to_owned()).await?;
    }
    panda_licenses::check(&key, "b.id", None).await?;
    app.travel(14.days());

    assert!(panda_licenses::move_to(&license, "a.id".to_owned()).await.is_err());

    Ok(())
}

/// Two sites that take turns, with a stop at a third where the key is never used.
#[laravel::test]
async fn a_detour_does_not_open_the_way_back(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let user = person().await?;
    let (license, key) = owned(&user, Some("a.id"), 12).await?;
    let go = async |domain: &str| panda_licenses::move_to(&license, domain.to_owned()).await;
    panda_licenses::check(&key, "a.id", None).await?;
    app.travel(14.days());
    go("b.id").await?;
    panda_licenses::check(&key, "b.id", None).await?;
    app.travel(14.days());

    go("kosong.id").await?;
    assert!(go("a.id").await.is_err(), "left fourteen days ago");
    // Going back to where it was last in use undoes the move, and no more than that.
    go("b.id").await?;
    assert!(go("a.id").await.is_err(), "by way of the last one");
    app.travel(14.days());
    go("a.id").await?;

    Ok(())
}

#[laravel::test]
async fn a_move_by_the_operator_counts_too(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let user = person().await?;
    let (license, key) = owned(&user, Some("a.id"), 12).await?;
    panda_licenses::check(&key, "a.id", None).await?;
    panda_licenses::change(again(&license).await?, details(&user.email, Some("b.id"))).await?;
    panda_licenses::check(&key, "b.id", None).await?;
    app.travel(14.days());

    assert!(panda_licenses::move_to(&license, "a.id".to_owned()).await.is_err());
    panda_licenses::move_to(&license, "c.id".to_owned()).await?;

    Ok(())
}

#[laravel::test(app = selling)]
async fn a_new_holder_finds_nothing_of_the_one_before(_app: Application) -> laravel::Result<()> {
    let user = person().await?;
    let (license, _) = owned(&user, Some("toko.id"), 1).await?;
    let terms = panda_terms::current().await?;
    let paid = panda_orders::renew(&user, &license, Edition::Single, 1, &terms).await?;
    {
        let _midtrans = midtrans_for("1000000.00");
        panda_orders::sync(&paid).await?;
    }
    let unpaid = panda_orders::renew(&user, &license, Edition::Single, 3, &terms).await?;
    let moved = || details("baru@toko.id", Some("toko.id"));
    let account = BankAccount {
        bank: "BCA".to_owned(),
        number: "1".to_owned(),
        holder: "Budi".to_owned(),
    };
    let reason = Some("Panel galat sejak versi 1.2");
    let refund = panda_refunds::request(&user, &license, &account, reason).await?;
    assert!(
        panda_licenses::change(again(&license).await?, moved()).await.is_err(),
        "money is still owed"
    );
    panda_refunds::withdraw(&refund).await?;
    let mut unpaid = PandaOrder::find_or_fail(unpaid.id).await?;
    update!(unpaid {
        status: InvoiceStatus::Pending
    })
    .await?;

    let license = panda_licenses::change(again(&license).await?, moved()).await?;

    assert_eq!(license.user_id, None);
    assert_eq!(
        PandaOrder::find_or_fail(unpaid.id).await?.status,
        InvoiceStatus::Expired
    );

    Ok(())
}

#[laravel::test(app = selling)]
async fn a_payment_after_the_account_is_gone_still_buys_a_license(_app: Application) -> laravel::Result<()> {
    let user = person().await?;
    let wanted = Purchase {
        edition: Edition::Single,
        domain: Some("toko.id".to_owned()),
        name: "Toko Maju".to_owned(),
        months: 1,
    };
    let order = panda_orders::purchase(&user, wanted, &panda_terms::current().await?).await?;
    account_lifecycle::delete(user.clone()).await?;

    let mail = mail::fake();
    let _midtrans = midtrans_for("1000000.00");
    panda_orders::sync(&PandaOrder::find_or_fail(order.id).await?).await?;

    let license = PandaLicense::query().first().await?.expect("a license");
    assert_eq!((license.user_id, &license.holder_email), (None, &user.email));
    mail.assert_queued_where::<PandaNotice>(|sent| sent.has_to(&user.email));

    Ok(())
}

#[laravel::test]
async fn holders_are_reminded_once_at_each_stage(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let user = person().await?;
    let (license, _) = owned(&user, Some("toko.id"), 1).await?;
    let (revoked, _) = owned(&user, Some("lain.id"), 1).await?;
    panda_licenses::revoke(revoked).await?;
    let (unclaimed, _) = panda_licenses::issue(details("budi@lain.id", Some("budi.id")), 1).await?;
    let mut unclaimed = unclaimed;
    let left = async |days: i64| -> laravel::Result<()> {
        let mut license = again(&license).await?;
        update!(license {
            ends_at: laravel::now().plus(days.days()).timestamp()
        })
        .await
    };
    update!(unclaimed {
        ends_at: laravel::now().plus(400.days()).timestamp()
    })
    .await?;

    // Day 10 comes after a day on which the scheduler was down.
    for (days, sent) in [(15, 0), (14, 1), (10, 0), (7, 1), (6, 0), (1, 1), (1, 0)] {
        left(days).await?;
        let mail = mail::fake();
        app.command("panda:remind").await.assert_successful();
        mail.assert_queued_times::<PandaNotice>(sent);
        if sent == 1 {
            mail.assert_queued_where::<PandaNotice>(|sent| sent.has_to(&user.email));
        }
    }
    left(3).await?;
    assert_eq!(again(&license).await?.reminded_days, Some(1));
    let extended = panda_licenses::extend(again(&license).await?, 1).await?;
    assert_eq!(extended.reminded_days, None);

    update!(unclaimed {
        ends_at: laravel::now().plus(5.days()).timestamp()
    })
    .await?;
    let mail = mail::fake();
    panda_licenses::remind().await?;
    mail.assert_queued_where::<PandaNotice>(|sent| sent.has_to("budi@lain.id"));
    // Going straight to seven days leaves out the fourteen that were missed.
    assert_eq!(again(&unclaimed).await?.reminded_days, Some(7));

    Ok(())
}

#[laravel::test(app = selling)]
async fn deleting_an_account_leaves_its_licenses_running(app: Application) -> laravel::Result<()> {
    let user = person().await?;
    let terms = panda_terms::current().await?;
    let wanted = |domain: &str| Purchase {
        edition: Edition::Single,
        domain: Some(domain.to_owned()),
        name: "Toko Maju".to_owned(),
        months: 1,
    };
    let paid = panda_orders::purchase(&user, wanted("toko.id"), &terms).await?;
    {
        let _midtrans = client::fake().with(
            "api.sandbox.midtrans.com/v2/*/status",
            json!({ "status_code": "200", "gross_amount": "1000000.00", "transaction_status": "settlement" }),
        );
        panda_orders::sync(&paid).await?;
    }
    let license = PandaLicense::query().first().await?.expect("a license");
    let unpaid = panda_orders::purchase(&user, wanted("lain.id"), &terms).await?;
    let account = BankAccount {
        bank: "BCA".to_owned(),
        number: "1".to_owned(),
        holder: "Budi".to_owned(),
    };
    let refund = panda_refunds::request(&user, &license, &account, None).await?;
    assert!(
        account_lifecycle::delete(user.clone()).await.is_err(),
        "money is still owed"
    );
    panda_refunds::withdraw(&refund).await?;

    let mail = mail::fake();
    account_lifecycle::delete(user.clone()).await?;

    mail.assert_queued_where::<SecurityNotice>(|sent| sent.html().is_some_and(|html| html.contains("bukti transaksi")));
    let license = again(&license).await?;
    assert_eq!((license.user_id, license.revoked_at), (None, None::<Timestamp>));
    let paid = PandaOrder::find_or_fail(paid.id).await?;
    assert_eq!((paid.user_id, paid.buyer_email.as_str()), (None, user.email.as_str()));
    assert_eq!(
        PandaOrder::find_or_fail(unpaid.id).await?.status,
        InvoiceStatus::Expired
    );

    app.travel(8.days());
    panda_orders::reconcile().await?;
    assert!(PandaOrder::find(unpaid.id).await?.is_none());
    assert!(PandaOrder::find(paid.id).await?.is_some());

    Ok(())
}

/// Midtrans, for someone who opens the payment page and pays there.
fn midtrans() -> client::HttpFake {
    midtrans_for("3000000.00")
}

fn midtrans_for(amount: &str) -> client::HttpFake {
    client::fake()
        .with(
            "app.sandbox.midtrans.com/snap/v1/transactions",
            json!({ "redirect_url": "https://app.sandbox.midtrans.com/snap/v4/redirection/tok-1" }),
        )
        .with(
            "api.sandbox.midtrans.com/v2/*/status",
            json!({
                "status_code": "200",
                "gross_amount": amount,
                "transaction_status": "settlement",
                "payment_type": "qris",
            }),
        )
}

#[laravel::test(app = selling)]
async fn a_developer_buys_a_key_without_a_tenant(app: Application) -> laravel::Result<()> {
    let user = person().await?;
    app.get("/panda-panel")
        .acting_as(&user)
        .await
        .assert_inertia()
        .component("panda/Licenses")
        .equals("shop.open", true)
        .equals("shop.prices", json!({ "single": 1_000_000, "saas": 3_000_000 }));
    app.get("/panda-panel/orders/create")
        .acting_as(&user)
        .await
        .assert_inertia()
        .component("panda/NewOrder")
        .equals("holderName", user.name.as_str());

    let form = json!({
        "edition": "single",
        "domain": "https://www.tokomaju.id/admin",
        "holder_name": "PT Toko Maju",
        "months": 3,
        "accepted": true,
        "terms": panda_terms::current().await?.id,
    });
    let without = |field: &str, value: serde_json::Value| {
        let mut form = form.clone();
        form[field] = value;
        form
    };
    for (field, value) in [
        ("accepted", json!(false)),
        ("edition", json!(null)),
        ("domain", json!("co.id")),
        ("months", json!(2)),
        ("holder_name", json!("")),
    ] {
        app.post("/panda-panel/orders")
            .acting_as(&user)
            .json(without(field, value))
            .await
            .assert_invalid(&[field]);
    }
    app.post("/panda-panel/orders")
        .acting_as(&user)
        .json(without("terms", json!(999)))
        .await
        .assert_invalid(&["accepted"]);

    let bought = app
        .post("/panda-panel/orders")
        .acting_as(&user)
        .json(form.clone())
        .await;
    let order = PandaOrder::query().first().await?.expect("an order");
    let page = format!("/panda-panel/orders/{}", order.number);
    bought.assert_redirect_to(&page);
    assert_eq!(order.domain.as_deref(), Some("tokomaju.id"));

    let _midtrans = midtrans();
    app.post(format!("{page}/payment"))
        .acting_as(&user)
        .await
        .assert_redirect_to("https://app.sandbox.midtrans.com/snap/v4/redirection/tok-1");
    app.get(format!("{page}?order_id={}", order.number))
        .acting_as(&user)
        .await
        .assert_inertia()
        .component("panda/Order")
        .equals("order.status", "paid");
    let license = PandaLicense::query().first().await?.expect("a license");

    app.get(format!("/panda-panel/licenses/{}", license.id))
        .acting_as(&user)
        .await
        .assert_dont_see(license.key.as_str())
        .assert_inertia()
        .component("panda/License")
        .equals("license.keyHint", license.key_hint.as_str())
        .equals("refundOffer.amount", 3_000_000);
    app.get(format!("{page}/contract"))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_see("PT Toko Maju")
        .assert_dont_see(license.key.as_str());

    Ok(())
}

#[laravel::test(app = selling)]
async fn the_key_is_shown_for_the_password_and_only_once(app: Application) -> laravel::Result<()> {
    let user = person().await?;
    let (license, key) = owned(&user, Some("toko.id"), 1).await?;
    let page = format!("/panda-panel/licenses/{}", license.id);
    for path in ["key-reveal", "key"] {
        for password in ["", "salah"] {
            app.post(format!("{page}/{path}"))
                .acting_as(&user)
                .form([("current_password", password)])
                .await
                .assert_invalid(&["current_password"]);
        }
    }

    let mail = mail::fake();
    let shown = app
        .post(format!("{page}/key-reveal"))
        .acting_as(&user)
        .form([("current_password", "password")])
        .await;
    shown.assert_redirect_to(&page);
    let visit = async || app.get(&page).acting_as(&user).with_cookies_from(&shown).await;
    visit()
        .await
        .assert_inertia()
        .missing("licenseKey")
        .flash("licenseKey", key.as_str());
    visit().await.assert_dont_see(&key);
    mail.assert_queued_where::<SecurityNotice>(|sent| {
        sent.has_to(&user.email) && sent.html().is_some_and(|html| !html.contains(&key))
    });

    app.post(format!("{page}/key"))
        .acting_as(&user)
        .form([("current_password", "password")])
        .await
        .assert_redirect_to(&page);
    assert_ne!(again(&license).await?.key.as_str(), key);

    Ok(())
}

#[laravel::test(app = selling)]
async fn someone_without_a_password_is_told_how_to_get_one(app: Application) -> laravel::Result<()> {
    let mut user = person().await?;
    update!(user { password: None }).await?;
    let (license, _) = owned(&user, Some("toko.id"), 1).await?;

    let response = app
        .post(format!("/panda-panel/licenses/{}/key-reveal", license.id))
        .acting_as(&user)
        .json(json!({ "current_password": "apa saja" }))
        .await;

    response.assert_invalid(&["current_password"]);
    response.assert_see("Lupa password");

    Ok(())
}

#[laravel::test(app = selling)]
async fn what_belongs_to_someone_else_is_not_there(app: Application) -> laravel::Result<()> {
    let owner = person().await?;
    let stranger = person().await?;
    let (license, _) = owned(&owner, Some("toko.id"), 1).await?;
    let terms = panda_terms::current().await?;
    let order = panda_orders::renew(&owner, &license, Edition::Single, 1, &terms).await?;
    let license = format!("/panda-panel/licenses/{}", license.id);
    let order = format!("/panda-panel/orders/{}", order.number);
    let filled = json!({
        "accepted": true, "terms": terms.id, "months": 1, "domain": "lain.id", "current_password": "password",
        "bank": "BCA", "account_number": "1", "account_holder": "Budi",
    });

    for path in [license.clone(), order.clone(), format!("{order}/contract")] {
        app.get(&path).acting_as(&stranger).await.assert_not_found();
        app.get(&path).acting_as(&owner).await.assert_ok();
        app.get(&path).await.assert_redirect_to("/login");
    }
    for path in ["renewals", "upgrade", "key", "key-reveal", "refund"].map(|name| format!("{license}/{name}")) {
        app.post(&path)
            .acting_as(&stranger)
            .json(filled.clone())
            .await
            .assert_not_found();
    }
    for path in ["payment", "status"].map(|name| format!("{order}/{name}")) {
        app.post(&path).acting_as(&stranger).await.assert_not_found();
    }
    // Not even that there is something to fill in.
    for path in ["key", "key-reveal", "refund"].map(|name| format!("{license}/{name}")) {
        app.post(&path)
            .acting_as(&stranger)
            .json(json!({}))
            .await
            .assert_not_found();
    }
    app.put(format!("{license}/domain"))
        .acting_as(&stranger)
        .json(filled.clone())
        .await
        .assert_not_found();
    app.put(format!("{license}/refund"))
        .acting_as(&stranger)
        .json(filled)
        .await
        .assert_not_found();
    app.delete(format!("{license}/refund"))
        .acting_as(&stranger)
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test(app = selling)]
async fn the_holder_looks_after_the_license(app: Application) -> laravel::Result<()> {
    let user = person().await?;
    let (license, _) = owned(&user, None, 1).await?;
    let page = format!("/panda-panel/licenses/{}", license.id);
    let terms = panda_terms::current().await?.id;

    app.put(format!("{page}/domain"))
        .acting_as(&user)
        .form([("domain", "vercel.app")])
        .await
        .assert_invalid(&["domain"]);
    app.put(format!("{page}/domain"))
        .acting_as(&user)
        .form([("domain", "https://tokomaju.id")])
        .await
        .assert_redirect();
    assert_eq!(again(&license).await?.domain.as_deref(), Some("tokomaju.id"));

    for (path, amount) in [("renewals", 1_000_000), ("upgrade", 2_000_000)] {
        app.post(format!("{page}/{path}"))
            .acting_as(&user)
            .json(json!({ "months": 1 }))
            .await
            .assert_invalid(&["accepted"]);
        app.post(format!("{page}/{path}"))
            .acting_as(&user)
            .json(json!({ "months": 1, "accepted": true, "terms": terms }))
            .await
            .assert_redirect();
        app.assert_database_has("panda_orders", json!({ "amount": amount, "status": "pending" }))
            .await;
    }

    Ok(())
}

#[laravel::test]
async fn licenses_can_be_looked_after_while_nothing_is_sold(app: Application) -> laravel::Result<()> {
    let user = person().await?;
    let (license, _) = owned(&user, Some("toko.id"), 1).await?;

    app.get(format!("/panda-panel/licenses/{}", license.id))
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("shop.open", false)
        .equals("license.domain", "toko.id");
    app.post("/panda-panel/orders")
        .acting_as(&user)
        .json(json!({
            "edition": "single", "holder_name": "Toko", "months": 1, "accepted": true,
            "terms": panda_terms::current().await?.id,
        }))
        .await
        .assert_invalid(&["order"]);

    Ok(())
}

#[laravel::test]
async fn anyone_can_read_the_terms(app: Application) {
    app.get("/panda-panel/terms")
        .await
        .assert_inertia()
        .component("panda/Terms");
    app.get("/panda-panel").await.assert_redirect_to("/login");
}

#[laravel::test(app = selling)]
async fn an_unproven_address_buys_nothing(app: Application) -> laravel::Result<()> {
    let user = User::factory().unverified().create().await?;
    for path in ["/panda-panel", "/panda-panel/orders/create"] {
        app.get(path).acting_as(&user).await.assert_redirect_to("/verify-email");
    }
    app.post("/panda-panel/orders").acting_as(&user).await.assert_redirect();
    assert_eq!(PandaOrder::query().count().await?, 0);

    Ok(())
}

#[laravel::test(app = selling)]
async fn coming_back_from_the_payment_page_asks_midtrans_only_so_often(app: Application) -> laravel::Result<()> {
    let user = person().await?;
    let (license, _) = owned(&user, Some("toko.id"), 1).await?;
    let terms = panda_terms::current().await?;
    let order = panda_orders::renew(&user, &license, Edition::Single, 1, &terms).await?;
    let midtrans = client::fake().with("api.sandbox.midtrans.com/v2/*/status", json!({ "status_code": "404" }));

    for _ in 0..12 {
        app.get(format!("/panda-panel/orders/{0}?order_id={0}", order.number))
            .acting_as(&user)
            .await
            .assert_ok();
    }

    midtrans.assert_sent_count(10);

    Ok(())
}

#[laravel::test(app = selling)]
async fn a_bank_account_is_not_left_in_the_session(app: Application) -> laravel::Result<()> {
    let user = person().await?;
    let (license, _) = owned(&user, Some("toko.id"), 1).await?;
    let form = [
        ("bank", "BCA"),
        ("account_number", "5550001234"),
        ("account_holder", "Budi"),
        ("reason", "Panel galat"),
        ("current_password", ""),
    ];

    app.post(format!("/panda-panel/licenses/{}/refund", license.id))
        .acting_as(&user)
        .form(form)
        .await
        .assert_invalid(&["current_password"])
        .assert_session_has_input("reason", "Panel galat")
        .assert_session_missing_input("bank")
        .assert_session_missing_input("account_number")
        .assert_session_missing_input("account_holder");

    Ok(())
}

#[laravel::test(app = selling)]
async fn a_refund_is_asked_for_corrected_and_taken_back(app: Application) -> laravel::Result<()> {
    let user = person().await?;
    let terms = panda_terms::current().await?;
    let wanted = Purchase {
        edition: Edition::Saas,
        domain: Some("toko.id".to_owned()),
        name: "Toko Maju".to_owned(),
        months: 1,
    };
    let order = panda_orders::purchase(&user, wanted, &terms).await?;
    let _midtrans = midtrans();
    panda_orders::sync(&order).await?;
    let license = PandaLicense::query().first().await?.expect("a license");
    let refund = format!("/panda-panel/licenses/{}/refund", license.id);
    let form = |number: &str, password: &str| json!({ "bank": "BCA", "account_number": number, "account_holder": "Budi", "current_password": password });

    app.post(&refund)
        .acting_as(&user)
        .json(form("111", "salah"))
        .await
        .assert_invalid(&["current_password"]);
    app.post(&refund)
        .acting_as(&user)
        .json(form("111", "password"))
        .await
        .assert_redirect();
    app.put(&refund)
        .acting_as(&user)
        .json(form("222", "password"))
        .await
        .assert_redirect();
    let asked = panda_refunds::open_for(license.id).await?.expect("a refund");
    assert_eq!(
        panda_refunds::destination(&asked)
            .map(|account| account.number)
            .as_deref(),
        Some("222")
    );
    app.get(format!("/panda-panel/licenses/{}", license.id))
        .acting_as(&user)
        .await
        .assert_dont_see("222")
        .assert_inertia()
        .equals("refund.status", "requested");
    app.delete(&refund).acting_as(&user).await.assert_redirect();
    assert!(panda_refunds::open_for(license.id).await?.is_none());

    Ok(())
}
