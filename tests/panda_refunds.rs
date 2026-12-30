use app::actions::panda_orders::{self, Purchase, Resolution};
use app::actions::{account_lifecycle, panda_licenses, panda_refunds, panda_terms};
use app::mail::PandaNotice;
use app::models::{
    BankAccount, Edition, InvoiceStatus, PandaLicense, PandaOrder, PandaRefund, RefundStatus, Review, Standing, User,
};
use laravel::http::client;
use laravel::mail;
use laravel::model::update;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use serde_json::json;

fn selling() -> Application {
    app::testing::configure()
        .with_env("PAYMENT_PROVIDER", "midtrans")
        .with_env("MIDTRANS_SERVER_KEY", "SB-Mid-server-test")
        .with_env("PANDA_SELLER_EMAIL", "jual@panda.id")
        .create()
}

async fn buyer() -> laravel::Result<User> {
    let user = User::factory().create().await?;

    User::find_or_fail(user.id).await
}

fn account() -> BankAccount {
    BankAccount {
        bank: "BCA".to_owned(),
        number: "1234567890".to_owned(),
        holder: "Budi Santoso".to_owned(),
    }
}

async fn pay(order: &PandaOrder) -> laravel::Result<PandaOrder> {
    hear(order, "settlement").await
}

async fn hear(order: &PandaOrder, transaction_status: &str) -> laravel::Result<PandaOrder> {
    let _midtrans = client::fake().with(
        "api.sandbox.midtrans.com/v2/*/status",
        json!({
            "status_code": "200",
            "gross_amount": format!("{}.00", order.amount),
            "transaction_status": transaction_status,
            "payment_type": "bank_transfer",
        }),
    );
    panda_orders::sync(order).await?;

    PandaOrder::find_or_fail(order.id).await
}

async fn bought(user: &User, domain: &str) -> laravel::Result<PandaLicense> {
    let wanted = Purchase {
        edition: Edition::Single,
        domain: Some(domain.to_owned()),
        name: "Toko Maju".to_owned(),
        months: 1,
    };
    let order = panda_orders::purchase(user, wanted, &panda_terms::current().await?).await?;
    let license_id = pay(&order).await?.panda_license_id.expect("a license");

    PandaLicense::find_or_fail(license_id).await
}

async fn fresh(refund: &PandaRefund) -> laravel::Result<PandaRefund> {
    PandaRefund::find_or_fail(refund.id).await
}

#[laravel::test(app = selling)]
async fn everything_paid_comes_back_within_fourteen_days(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let mail = mail::fake();
    let user = buyer().await?;
    let license = bought(&user, "toko.id").await?;
    let terms = panda_terms::current().await?;
    pay(&panda_orders::renew(&user, &license, Edition::Single, 3, &terms).await?).await?;
    app.travel(13.days());

    let offer = panda_refunds::offer(&user, &license).await?.expect("an offer");
    assert_eq!(offer.amount, 4_000_000);
    assert!(offer.by_right_until.is_some());
    let refund = panda_refunds::request(&user, &license, &account(), None).await?;
    assert!(refund.by_right);
    mail.assert_queued_where::<PandaNotice>(|sent| {
        sent.has_to("jual@panda.id") && sent.html().is_some_and(|html| !html.contains("1234567890"))
    });
    assert_eq!(
        PandaLicense::find_or_fail(license.id).await?.standing(),
        Standing::Active
    );
    assert!(panda_refunds::reject(&refund, "tidak boleh").await.is_err());

    assert!(
        panda_refunds::complete(&refund, None).await.is_err(),
        "not before it is being sent"
    );
    panda_refunds::begin(&refund).await?;
    assert_eq!(panda_refunds::destination(&fresh(&refund).await?), Some(account()));
    // What the operator typed doesn't matter when all of it is owed.
    panda_refunds::complete(&refund, Some(1)).await?;

    let refund = fresh(&refund).await?;
    assert_eq!(
        (refund.status, refund.amount),
        (RefundStatus::Completed, Some(4_000_000))
    );
    assert!(refund.destination.is_none());
    assert_eq!(
        PandaLicense::find_or_fail(license.id).await?.standing(),
        Standing::Revoked
    );
    for order in PandaOrder::query().get().await? {
        assert_eq!(order.status, InvoiceStatus::Refunded);
    }
    assert_eq!(panda_refunds::offer(&user, &license).await?, None);

    Ok(())
}

#[laravel::test(app = selling)]
async fn from_the_fifteenth_day_a_reason_is_needed(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let mail = mail::fake();
    let user = buyer().await?;
    let license = bought(&user, "toko.id").await?;
    app.travel(14.days());

    assert_eq!(
        panda_refunds::offer(&user, &license)
            .await?
            .expect("an offer")
            .by_right_until,
        None
    );
    for reason in [None, Some("  rusak  ")] {
        assert!(
            panda_refunds::request(&user, &license, &account(), reason)
                .await
                .is_err()
        );
    }
    let reason = Some("Panel galat sejak versi 1.2");
    let refund = panda_refunds::request(&user, &license, &account(), reason).await?;
    assert!(!refund.by_right);
    panda_refunds::reject(&refund, "Galatnya berasal dari kode Anda.").await?;

    let refund = fresh(&refund).await?;
    assert_eq!(refund.status, RefundStatus::Rejected);
    assert!(refund.destination.is_none());
    assert_eq!(
        PandaLicense::find_or_fail(license.id).await?.standing(),
        Standing::Active
    );
    mail.assert_queued_where::<PandaNotice>(|sent| {
        sent.has_to(&user.email) && sent.html().is_some_and(|html| html.contains("Galatnya berasal"))
    });

    let refund = panda_refunds::request(&user, &license, &account(), reason).await?;
    panda_refunds::begin(&refund).await?;
    assert!(
        panda_refunds::complete(&refund, Some(1_000_001)).await.is_err(),
        "more than was paid"
    );
    panda_refunds::complete(&refund, Some(400_000)).await?;
    assert_eq!(fresh(&refund).await?.amount, Some(400_000));

    Ok(())
}

#[laravel::test(app = selling)]
async fn once_the_money_is_on_its_way_the_buyer_cannot_take_it_back(_app: Application) -> laravel::Result<()> {
    let user = buyer().await?;
    let license = bought(&user, "toko.id").await?;
    let refund = panda_refunds::request(&user, &license, &account(), None).await?;
    panda_refunds::begin(&refund).await?;

    assert!(panda_refunds::withdraw(&refund).await.is_err());
    assert!(panda_refunds::correct(&refund, &account()).await.is_err());

    // Unless the operator couldn't send it. The right then still counts from the first request.
    panda_refunds::send_back(&refund, "Nomor rekening tidak dikenal.").await?;
    let corrected = BankAccount {
        number: "0987654321".to_owned(),
        ..account()
    };
    panda_refunds::correct(&refund, &corrected).await?;
    let refund = fresh(&refund).await?;
    assert_eq!(panda_refunds::destination(&refund), Some(corrected));
    assert!(refund.by_right);

    panda_refunds::withdraw(&refund).await?;
    let withdrawn = fresh(&refund).await?;
    assert_eq!(withdrawn.status, RefundStatus::Withdrawn);
    assert!(withdrawn.destination.is_none());
    assert!(panda_refunds::begin(&refund).await.is_err());
    // Having changed their mind once doesn't cost them the right.
    assert!(
        panda_refunds::request(&user, &license, &account(), None)
            .await?
            .by_right
    );

    Ok(())
}

/// The buyer still pays an old bill while the operator is transferring what was owed until then.
#[laravel::test(app = selling)]
async fn a_payment_during_the_refund_is_not_part_of_it(_app: Application) -> laravel::Result<()> {
    let user = buyer().await?;
    let license = bought(&user, "toko.id").await?;
    let terms = panda_terms::current().await?;
    let counted = panda_orders::renew(&user, &license, Edition::Single, 1, &terms).await?;
    let late = panda_orders::renew(&user, &license, Edition::Single, 3, &terms).await?;
    let refund = panda_refunds::request(&user, &license, &account(), None).await?;
    let counted = pay(&counted).await?;
    assert_eq!(counted.open_review(), Some(Review::Refunding));

    panda_refunds::begin(&refund).await?;
    let late = pay(&late).await?;

    assert_eq!(fresh(&refund).await?.amount, Some(2_000_000));
    // One is on its way back already, so it can't be sent back by itself as well.
    assert!(
        panda_orders::resolve(&counted, Resolution::Returned, None)
            .await
            .is_err()
    );
    panda_refunds::complete(&refund, None).await?;
    let counted = PandaOrder::find_or_fail(counted.id).await?;
    assert_eq!((counted.status, counted.review), (InvoiceStatus::Refunded, None));
    let late = PandaOrder::find_or_fail(late.id).await?;
    assert_eq!(
        (late.status, late.open_review()),
        (InvoiceStatus::Paid, Some(Review::Refunding))
    );
    let late = panda_orders::resolve(&late, Resolution::Returned, None).await?;
    assert_eq!(late.status, InvoiceStatus::Refunded);

    Ok(())
}

#[laravel::test(app = selling)]
async fn money_that_went_back_is_not_forgotten_when_the_refund_stops(app: Application) -> laravel::Result<()> {
    let user = buyer().await?;
    let sent_back = bought(&user, "satu.id").await?;
    let turned_down = bought(&user, "dua.id").await?;
    app.travel(15.days());
    let order_of = async |license: &PandaLicense| {
        PandaOrder::query()
            .filter(PandaOrder::panda_license_id.eq(Some(license.id)))
            .first()
            .await?
            .or_abort(404)
    };

    for license in [&sent_back, &turned_down] {
        let reason = Some("Panel galat sejak versi 1.2");
        let refund = panda_refunds::request(&user, license, &account(), reason).await?;
        panda_refunds::begin(&refund).await?;
        let order = hear(&order_of(license).await?, "refund").await?;
        assert_eq!(order.open_review(), None, "the operator is doing this");

        if license.id == sent_back.id {
            panda_refunds::send_back(&refund, "Nomor rekening tidak dikenal.").await?;
        } else {
            panda_refunds::reject(&refund, "Galatnya berasal dari kode Anda.").await?;
        }

        let order = order_of(license).await?;
        assert_eq!(
            (order.status, order.open_review()),
            (InvoiceStatus::Refunded, Some(Review::Reversed))
        );
    }

    Ok(())
}

#[laravel::test(app = selling)]
async fn no_reason_is_needed_only_once_for_each_buyer(_app: Application) -> laravel::Result<()> {
    let user = buyer().await?;
    let first = bought(&user, "satu.id").await?;
    let second = bought(&user, "dua.id").await?;
    let refund = panda_refunds::request(&user, &first, &account(), None).await?;
    assert!(
        panda_refunds::request(&user, &first, &account(), None).await.is_err(),
        "already asked"
    );
    assert!(
        panda_refunds::request(&user, &second, &account(), None).await.is_err(),
        "the right is in use"
    );
    panda_refunds::begin(&refund).await?;
    panda_refunds::complete(&refund, None).await?;
    assert_eq!(
        panda_refunds::offer(&user, &second)
            .await?
            .expect("an offer")
            .by_right_until,
        None
    );

    // Neither does a new account with the same address make another buyer.
    account_lifecycle::delete(user.clone()).await?;
    let mut returned = buyer().await?;
    update!(returned {
        email: user.email.to_uppercase()
    })
    .await?;
    let third = bought(&returned, "tiga.id").await?;
    assert_eq!(
        panda_refunds::offer(&returned, &third)
            .await?
            .expect("an offer")
            .by_right_until,
        None
    );

    Ok(())
}

#[laravel::test(app = selling)]
async fn only_what_this_buyer_paid_comes_back(_app: Application) -> laravel::Result<()> {
    let earlier = buyer().await?;
    let license = bought(&earlier, "toko.id").await?;
    let mut license = PandaLicense::find_or_fail(license.id).await?;
    let user = buyer().await?;
    update!(license { user_id: Some(user.id) }).await?;
    assert_eq!(panda_refunds::offer(&user, &license).await?, None);

    let terms = panda_terms::current().await?;
    pay(&panda_orders::renew(&user, &license, Edition::Single, 1, &terms).await?).await?;

    // A renewal isn't the purchase, so it takes a reason.
    let offer = panda_refunds::offer(&user, &license).await?.expect("an offer");
    assert_eq!((offer.amount, offer.by_right_until), (1_000_000, None));

    Ok(())
}

#[laravel::test(app = selling)]
async fn a_revoked_license_can_still_be_refunded(_app: Application) -> laravel::Result<()> {
    let user = buyer().await?;
    let license = bought(&user, "toko.id").await?;
    panda_licenses::revoke(license.clone()).await?;

    assert!(
        panda_refunds::request(&user, &license, &account(), None)
            .await?
            .by_right
    );

    Ok(())
}

#[laravel::test(app = selling)]
async fn play_money_is_never_paid_back_as_real(_app: Application) -> laravel::Result<()> {
    let user = buyer().await?;
    let license = bought(&user, "toko.id").await?;
    let mut order = PandaOrder::query().first().await?.expect("an order");
    // As it looks once Midtrans is switched over.
    update!(order { sandbox: false }).await?;

    assert_eq!(panda_refunds::offer(&user, &license).await?, None);

    Ok(())
}
