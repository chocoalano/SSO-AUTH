use app::actions::panda_licenses::{self, Details};
use app::actions::panda_orders::{self, Purchase};
use app::actions::{panda_refunds, panda_terms};
use app::models::{AuditEvent, BankAccount, Edition, InvoiceStatus, PandaLicense, PandaOrder, Review, Standing, User};
use app::support::totp;
use laravel::http::client;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::{Dates, ToSpan};
use serde_json::{Value, json};

const SECRET: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
const LIST: &str = "/superadmin/panda-licenses";

async fn superadmin() -> laravel::Result<User> {
    let user = User::factory().with_two_factor(SECRET).superadmin().create().await?;

    User::find_or_fail(user.id).await
}

fn current_code() -> String {
    let step = laravel::now().timestamp().as_second() / totp::PERIOD;

    totp::code_at(SECRET, step).expect("a valid secret")
}

fn fresh() -> Value {
    json!({ "auth_time": laravel::now().timestamp().as_second() })
}

async fn post(app: &Application, admin: &User, path: &str, body: Value) -> TestResponse {
    app.post(path).acting_as(admin).with_session(fresh()).json(body).await
}

fn new_license() -> Value {
    json!({
        "edition": "saas",
        "holder_name": "Toko Maju",
        "holder_email": "budi@tokomaju.id",
        "domain": "https://www.tokomaju.id/admin",
        "months": 3,
        "reason": "pembelian pertama",
    })
}

async fn license(name: &str, domain: &str) -> laravel::Result<(PandaLicense, String)> {
    let details = Details {
        edition: Edition::Single,
        name: name.to_owned(),
        email: format!("admin@{domain}"),
        domain: Some(domain.to_owned()),
    };

    panda_licenses::issue(details, 1).await
}

fn page_of(license: &PandaLicense) -> String {
    format!("{LIST}/{}", license.id)
}

/// The license's page after `shown` sent the browser there, which has the key the first time only and
/// never among the props, since the browser keeps those for its Back button.
async fn assert_shown_once(app: &Application, admin: &User, shown: &TestResponse, license: &PandaLicense) {
    let visit = async || {
        app.get(page_of(license))
            .acting_as(admin)
            .with_cookies_from(shown)
            .await
    };

    visit()
        .await
        .assert_inertia()
        .component("superadmin/PandaLicense")
        .missing("licenseKey")
        .flash("licenseKey", license.key.as_str());
    visit().await.assert_ok().assert_dont_see(license.key.as_str());
}

async fn last_action(license: &PandaLicense) -> laravel::Result<(String, Option<String>)> {
    let event = AuditEvent::query()
        .order_by(AuditEvent::id.desc())
        .first()
        .await?
        .expect("an audit event");
    assert!(
        event
            .target
            .expect("a target")
            .ends_with(&format!(" · #{}", license.id))
    );

    Ok((event.action, event.reason))
}

#[laravel::test]
async fn a_new_key_is_shown_once_and_never_kept_readable(app: Application) -> laravel::Result<()> {
    let admin = superadmin().await?;

    let created = post(&app, &admin, LIST, new_license()).await;
    let license = PandaLicense::query().first().await?.expect("issued");
    created.assert_redirect_to(page_of(&license));
    assert_eq!(license.edition, Edition::Saas);
    assert_eq!(license.domain.as_deref(), Some("tokomaju.id"));
    assert_eq!(license.ends_at, license.starts_at.plus(3_i64.months()));
    assert_eq!(
        last_action(&license).await?,
        (
            "admin_panda_license_issued".to_owned(),
            Some("pembelian pertama".to_owned())
        )
    );
    let flashed = created.session("panda_license_key").expect("flashed").to_string();
    assert!(!flashed.contains(license.key.as_str()));

    assert_shown_once(&app, &admin, &created, &license).await;
    app.get(page_of(&license))
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals("license.edition", "saas")
        .equals("license.holderName", "Toko Maju")
        .equals("license.standing", "active")
        .has_count("history", 1);

    for page in [page_of(&license), LIST.to_owned()] {
        app.get(&page)
            .acting_as(&admin)
            .await
            .assert_ok()
            .assert_dont_see(license.key.as_str())
            .assert_dont_see(&license.key_hash);
    }

    Ok(())
}

#[laravel::test]
async fn a_license_that_makes_no_sense_is_not_issued(app: Application) -> laravel::Result<()> {
    let admin = superadmin().await?;

    for (field, value) in [
        ("edition", Value::Null),
        ("edition", json!("")),
        ("edition", json!("gratis")),
        ("holder_name", json!("")),
        ("holder_name", json!("x".repeat(201))),
        ("holder_email", json!("bukan-email")),
        ("domain", json!("127.0.0.1")),
        ("domain", json!("toko.test")),
        ("months", json!(2)),
        ("months", Value::Null),
        ("reason", json!("")),
    ] {
        let mut body = new_license();
        body[field] = value;

        post(&app, &admin, LIST, body).await.assert_invalid(&[field]);
    }
    assert_eq!(PandaLicense::query().count().await?, 0);

    // The longest name still fits the audit trail, along with the license's number.
    let mut body = new_license();
    body["holder_name"] = json!("x".repeat(200));
    post(&app, &admin, LIST, body).await.assert_redirect();

    Ok(())
}

#[laravel::test]
async fn the_list_is_searched_and_filtered(app: Application) -> laravel::Result<()> {
    let admin = superadmin().await?;
    let (ending, _) = license("Akan Habis", "habis-sebentar.id").await?;
    app.travel(20.days());
    let (active, _) = license("Masih Lama", "lama.id").await?;
    let (revoked, _) = license("Dicabut", "cabut.id").await?;
    panda_licenses::revoke(revoked.clone()).await?;

    let listed = async |query: &str| {
        let page = app.get(format!("{LIST}{query}")).acting_as(&admin).await;
        page.assert_inertia().component("superadmin/PandaLicenses");

        page
    };

    listed("")
        .await
        .assert_inertia()
        .has_count("licenses.data", 3)
        .equals("licenses.data.0.id", revoked.id)
        .equals("licenses.data.0.standing", "revoked")
        .equals(
            "counts",
            json!({ "all": 3, "active": 2, "ending": 1, "expired": 0, "revoked": 1 }),
        );
    for (query, found) in [
        ("?status=ending", ending.id),
        ("?status=revoked", revoked.id),
        ("?q=lama.id", active.id),
        ("?q=masih", active.id),
    ] {
        listed(query)
            .await
            .assert_inertia()
            .has_count("licenses.data", 1)
            .equals("licenses.data.0.id", found);
    }

    app.travel(12.days());
    listed("?status=expired")
        .await
        .assert_inertia()
        .has_count("licenses.data", 1)
        .equals("licenses.data.0.id", ending.id);

    Ok(())
}

#[laravel::test]
async fn a_license_is_changed_extended_revoked_and_restored(app: Application) -> laravel::Result<()> {
    let admin = superadmin().await?;
    let (license, _) = license("Toko Maju", "tokomaju.id").await?;
    let page = page_of(&license);

    app.put(&page)
        .acting_as(&admin)
        .with_session(fresh())
        .json(json!({
            "edition": "saas",
            "holder_name": "Toko Maju Jaya",
            "holder_email": "siti@tokomaju.id",
            "domain": "",
            "reason": "pindah pemilik",
        }))
        .await
        .assert_redirect();
    let changed = PandaLicense::find_or_fail(license.id).await?;
    assert_eq!(changed.holder_name, "Toko Maju Jaya");
    assert_eq!((changed.edition, changed.domain), (Edition::Saas, None));
    assert_eq!(changed.key_hash, license.key_hash);
    assert_eq!(changed.ends_at, license.ends_at);
    assert_eq!(last_action(&license).await?.0, "admin_panda_license_changed");

    post(
        &app,
        &admin,
        &format!("{page}/extension"),
        json!({ "months": 6, "reason": "sudah membayar" }),
    )
    .await
    .assert_redirect();
    let extended = PandaLicense::find_or_fail(license.id).await?;
    assert_eq!(extended.ends_at, license.ends_at.plus(6_i64.months()));
    assert_eq!(last_action(&license).await?.0, "admin_panda_license_extended");
    post(
        &app,
        &admin,
        &format!("{page}/extension"),
        json!({ "months": 5, "reason": "sudah membayar" }),
    )
    .await
    .assert_invalid(&["months"]);

    let revocation = format!("{page}/revocation");
    post(&app, &admin, &revocation, json!({ "reason": "dana dikembalikan" }))
        .await
        .assert_redirect();
    let revoked = PandaLicense::find_or_fail(license.id).await?;
    assert_eq!(revoked.standing(), Standing::Revoked);
    assert_eq!(last_action(&license).await?.0, "admin_panda_license_revoked");

    app.delete(&revocation)
        .acting_as(&admin)
        .with_session(fresh())
        .json(json!({ "reason": "salah cabut" }))
        .await
        .assert_redirect();
    let restored = PandaLicense::find_or_fail(license.id).await?;
    assert_eq!(restored.standing(), Standing::Active);
    assert_eq!(restored.ends_at, extended.ends_at);
    assert_eq!(last_action(&license).await?.0, "admin_panda_license_restored");

    Ok(())
}

#[laravel::test]
async fn a_replaced_key_is_shown_once(app: Application) -> laravel::Result<()> {
    let admin = superadmin().await?;
    let (license, old) = license("Toko Maju", "tokomaju.id").await?;

    let replaced = post(
        &app,
        &admin,
        &format!("{}/key", page_of(&license)),
        json!({ "reason": "key bocor" }),
    )
    .await;

    let new = PandaLicense::find_or_fail(license.id).await?;
    assert_ne!(*new.key, old);
    assert_eq!(last_action(&license).await?.0, "admin_panda_license_key_replaced");
    assert_shown_once(&app, &admin, &replaced, &new).await;

    Ok(())
}

#[laravel::test]
async fn showing_a_key_always_asks_for_a_new_code(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let admin = superadmin().await?;
    let (license, key) = license("Toko Maju", "tokomaju.id").await?;
    let reveal = format!("{}/key-reveal", page_of(&license));

    // Freshly signed in, which is enough for a change...
    post(&app, &admin, &reveal, json!({ "reason": "pembeli kehilangan key" }))
        .await
        .assert_invalid(&["code"]);
    post(
        &app,
        &admin,
        &reveal,
        json!({ "reason": "pembeli kehilangan key", "code": "000000" }),
    )
    .await
    .assert_invalid(&["code"]);

    let with_code = json!({ "reason": "pembeli kehilangan key", "code": current_code() });
    let shown = post(&app, &admin, &reveal, with_code.clone()).await;
    shown.assert_redirect_to(page_of(&license));
    assert_eq!(last_action(&license).await?.0, "admin_panda_license_key_revealed");
    assert_eq!(*license.key, key);
    assert_shown_once(&app, &admin, &shown, &license).await;

    post(&app, &admin, &reveal, with_code).await.assert_invalid(&["code"]);

    Ok(())
}

#[laravel::test]
async fn nobody_but_a_superadmin_reaches_any_of_it(app: Application) -> laravel::Result<()> {
    let someone = User::factory().with_two_factor(SECRET).create().await?;
    let someone = User::find_or_fail(someone.id).await?;
    let (license, _) = license("Toko Maju", "tokomaju.id").await?;
    let page = page_of(&license);
    let body = json!({ "reason": "percobaan", "code": current_code(), "months": 1 });

    app.get(LIST).await.assert_redirect_to("/login");
    app.get(&page).acting_as(&someone).await.assert_not_found();
    app.put(&page)
        .acting_as(&someone)
        .json(new_license())
        .await
        .assert_not_found();
    for path in [
        LIST.to_owned(),
        format!("{page}/extension"),
        format!("{page}/key"),
        format!("{page}/key-reveal"),
        format!("{page}/revocation"),
    ] {
        post(&app, &someone, &path, body.clone()).await.assert_not_found();
    }

    let untouched = PandaLicense::find_or_fail(license.id).await?;
    assert_eq!(untouched.updated_at, license.updated_at);

    Ok(())
}

#[laravel::test]
async fn a_form_opened_before_the_buyer_upgraded_is_refused(app: Application) -> laravel::Result<()> {
    let admin = superadmin().await?;
    let (mut license, _) = license("Toko Maju", "tokomaju.id").await?;
    let form = json!({
        "edition": "single", "holder_name": "Toko Maju Jaya", "holder_email": "admin@tokomaju.id",
        "domain": "tokomaju.id", "seen_edition": "single", "seen_domain": "tokomaju.id", "reason": "ganti nama",
    });
    laravel::model::update!(license { edition: Edition::Saas }).await?;

    let put = async |body: Value| {
        app.put(page_of(&license))
            .acting_as(&admin)
            .with_session(fresh())
            .json(body)
            .await
    };
    put(form.clone()).await.assert_invalid(&["edition"]);
    assert_eq!(PandaLicense::find_or_fail(license.id).await?.edition, Edition::Saas);

    let mut current = form;
    current["edition"] = json!("saas");
    current["seen_edition"] = json!("saas");
    put(current).await.assert_redirect();
    assert_eq!(
        PandaLicense::find_or_fail(license.id).await?.holder_name,
        "Toko Maju Jaya"
    );

    Ok(())
}

#[laravel::test]
async fn time_lost_to_an_outage_is_given_back_in_days(app: Application) -> laravel::Result<()> {
    let admin = superadmin().await?;
    let (license, _) = license("Toko Maju", "tokomaju.id").await?;
    let path = format!("{}/extension", page_of(&license));

    for days in [0, 91] {
        post(&app, &admin, &path, json!({ "days": days, "reason": "server mati" }))
            .await
            .assert_invalid(&["days"]);
    }
    post(&app, &admin, &path, json!({ "days": 3, "reason": "server mati" }))
        .await
        .assert_redirect();

    assert_eq!(
        PandaLicense::find_or_fail(license.id).await?.ends_at,
        license.ends_at.plus(3_i64.days())
    );

    Ok(())
}

fn selling() -> Application {
    app::testing::configure()
        .with_env("PAYMENT_PROVIDER", "midtrans")
        .with_env("MIDTRANS_SERVER_KEY", "SB-Mid-server-test")
        .create()
}

async fn paid_license(user: &User) -> laravel::Result<(PandaLicense, PandaOrder)> {
    let wanted = Purchase {
        edition: Edition::Single,
        domain: Some("tokomaju.id".to_owned()),
        name: "Toko Maju".to_owned(),
        months: 1,
    };
    let order = panda_orders::purchase(user, wanted, &panda_terms::current().await?).await?;
    let _midtrans = client::fake().with(
        "api.sandbox.midtrans.com/v2/*/status",
        json!({ "status_code": "200", "gross_amount": "1000000.00", "transaction_status": "settlement" }),
    );
    panda_orders::sync(&order).await?;
    let order = PandaOrder::find_or_fail(order.id).await?;

    Ok((
        PandaLicense::find_or_fail(order.panda_license_id.expect("a license")).await?,
        order,
    ))
}

#[laravel::test(app = selling)]
async fn a_refund_is_worked_through(app: Application) -> laravel::Result<()> {
    let admin = superadmin().await?;
    let buyer = User::factory().create().await?;
    let buyer = User::find_or_fail(buyer.id).await?;
    let (license, _) = paid_license(&buyer).await?;
    let account = BankAccount {
        bank: "BCA".to_owned(),
        number: "5550001234".to_owned(),
        holder: "Budi".to_owned(),
    };
    panda_refunds::request(&buyer, &license, &account, None).await?;
    let page = page_of(&license);
    let why = || json!({ "reason": "permintaan pembeli" });
    let look = async || app.get(&page).acting_as(&admin).with_session(fresh()).await;

    app.get("/superadmin")
        .acting_as(&admin)
        .with_session(fresh())
        .await
        .assert_see("1 refund Panda Panel menunggu");
    look()
        .await
        .assert_dont_see("5550001234")
        .assert_inertia()
        .equals("refund.status", "requested");
    app.post(format!("{page}/refund/processing"))
        .acting_as(&buyer)
        .json(why())
        .await
        .assert_not_found();
    post(&app, &admin, &format!("{page}/refund/completion"), why())
        .await
        .assert_invalid(&["refund"]);
    post(&app, &admin, &format!("{page}/refund/processing"), why())
        .await
        .assert_redirect();
    look().await.assert_inertia().equals("destination.number", "5550001234");
    post(&app, &admin, &format!("{page}/refund/rejection"), why())
        .await
        .assert_invalid(&["refund"]);
    app.delete(format!("{page}/refund/processing"))
        .acting_as(&admin)
        .with_session(fresh())
        .json(why())
        .await
        .assert_redirect();
    post(&app, &admin, &format!("{page}/refund/processing"), why())
        .await
        .assert_redirect();
    post(&app, &admin, &format!("{page}/refund/completion"), why())
        .await
        .assert_redirect();

    assert_eq!(
        PandaLicense::find_or_fail(license.id).await?.standing(),
        Standing::Revoked
    );
    assert_eq!(last_action(&license).await?.0, "admin_panda_refund_completed");
    for event in AuditEvent::query().get().await? {
        assert!(!event.target.unwrap_or_default().contains("5550001234"));
    }
    look().await.assert_dont_see("5550001234");

    Ok(())
}

#[laravel::test(app = selling)]
async fn a_payment_that_did_not_fit_is_taken_off_the_list(app: Application) -> laravel::Result<()> {
    let admin = superadmin().await?;
    let buyer = User::factory().create().await?;
    let (license, mut order) = paid_license(&buyer).await?;
    laravel::model::update!(order {
        review: Some(Review::Changed)
    })
    .await?;
    let path = format!("/superadmin/panda-orders/{}/review", order.number);

    app.get(LIST)
        .acting_as(&admin)
        .with_session(fresh())
        .await
        .assert_inertia()
        .equals("reviews.0.number", order.number.as_str())
        .equals("trials", json!([license.id]));
    app.get("/superadmin")
        .acting_as(&admin)
        .with_session(fresh())
        .await
        .assert_see("1 pembayaran Panda Panel perlu ditinjau");
    app.post(&path)
        .acting_as(&buyer)
        .json(json!({ "resolution": "handled", "reason": "mencoba" }))
        .await
        .assert_not_found();
    post(&app, &admin, &path, json!({ "reason": "sudah dikirim" }))
        .await
        .assert_invalid(&["resolution"]);
    post(
        &app,
        &admin,
        &path,
        json!({ "resolution": "returned", "reason": "sudah dikirim" }),
    )
    .await
    .assert_redirect();

    let order = PandaOrder::find_or_fail(order.id).await?;
    assert_eq!((order.status, order.review), (InvoiceStatus::Refunded, None));
    assert_eq!(last_action(&license).await?.0, "admin_panda_order_returned");

    Ok(())
}

#[laravel::test(app = selling)]
async fn a_payment_without_a_license_is_put_on_one(app: Application) -> laravel::Result<()> {
    let admin = superadmin().await?;
    let buyer = User::factory().create().await?;
    let (license, mut order) = paid_license(&buyer).await?;
    laravel::model::update!(order {
        panda_license_id: None,
        review: Some(Review::Duplicate)
    })
    .await?;
    let path = format!("/superadmin/panda-orders/{}/review", order.number);

    app.get(LIST)
        .acting_as(&admin)
        .with_session(fresh())
        .await
        .assert_inertia()
        .equals("reviews.0.candidates.0.id", license.id);
    let mut form = json!({ "resolution": "handled", "reason": "lisensinya diperpanjang" });
    post(&app, &admin, &path, form.clone())
        .await
        .assert_invalid(&["license"]);
    form["license"] = json!(license.id);
    post(&app, &admin, &path, form).await.assert_redirect();

    let order = PandaOrder::find_or_fail(order.id).await?;
    assert_eq!((order.panda_license_id, order.review), (Some(license.id), None));
    assert_eq!(last_action(&license).await?.0, "admin_panda_order_handled");

    Ok(())
}
