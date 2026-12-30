use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde_json::json;

use super::{contact, license_row, order_row, revealing, shop};
use crate::actions::{panda_licenses, panda_orders, panda_refunds};
use crate::http::handlers::tenants::shell;
use crate::models::{InvoiceStatus, PandaLicense, PandaLicensePolicy, PandaOrder, PandaRefund, User};

pub async fn index(Authenticated(user): Authenticated<User>) -> laravel::Result<Page> {
    panda_licenses::claim(&user).await?;
    let licenses = panda_licenses::owned_by(&user).await?;
    let mut waiting = PandaOrder::query()
        .filter(
            PandaOrder::user_id.eq(Some(user.id))
                & (PandaOrder::status.eq(InvoiceStatus::Pending) | panda_orders::awaits_review()),
        )
        .order_by(PandaOrder::id.desc())
        .get()
        .await?;
    waiting.retain(|order| panda_orders::is_payable(order) || order.open_review().is_some());

    Ok(inertia::render(
        "panda/Licenses",
        props! {
            console => shell(&user, None).await?,
            shop => shop().await?,
            now => laravel::now().timestamp().as_second(),
            licenses => licenses.iter().map(license_row).collect::<Vec<_>>(),
            orders => waiting.iter().map(order_row).collect::<Vec<_>>(),
        },
    ))
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    session: Session,
    panda_license: PandaLicense,
) -> laravel::Result<Page> {
    // The link in a reminder may be the first its holder sees of the license.
    panda_licenses::claim(&user).await?;
    let license = PandaLicense::find_or_fail(panda_license.id).await?;
    user.authorize(PandaLicensePolicy::manage, &license).await?;

    let orders = PandaOrder::query()
        .filter(PandaOrder::user_id.eq(Some(user.id)) & PandaOrder::panda_license_id.eq(Some(license.id)))
        .order_by(PandaOrder::id.desc())
        .get()
        .await?;
    let refund = PandaRefund::query()
        .filter(PandaRefund::panda_license_id.eq(license.id) & PandaRefund::user_id.eq(Some(user.id)))
        .order_by(PandaRefund::id.desc())
        .first()
        .await?;
    let offer = panda_refunds::offer(&user, &license).await?;

    let page = inertia::render(
        "panda/License",
        props! {
            console => shell(&user, None).await?,
            shop => shop().await?,
            seller => contact(),
            now => laravel::now().timestamp().as_second(),
            license => license_row(&license),
            upgrade => panda_orders::upgrade_offer(&license),
            movableFrom => panda_licenses::movable_from(&license),
            orders => orders.iter().map(order_row).collect::<Vec<_>>(),
            refundOffer => offer.map(|offer| json!({ "amount": offer.amount, "byRightUntil": offer.by_right_until })),
            refund => refund,
        },
    );

    revealing(page, &session)
}
