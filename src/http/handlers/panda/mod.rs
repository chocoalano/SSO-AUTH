//! Where developers who use the Panda Panel package buy licenses and look after them.

pub mod license_domains;
pub mod license_key_reveals;
pub mod license_keys;
pub mod license_refunds;
pub mod license_renewals;
pub mod license_upgrades;
pub mod licenses;
pub mod order_contracts;
pub mod order_payments;
pub mod order_status_checks;
pub mod orders;
pub mod terms;

use laravel::crypt;
use laravel::inertia::Page;
use laravel::prelude::*;
use laravel::validation::invalid;
use serde_json::{Value, json};

use crate::actions::{panda_licenses, panda_orders, panda_terms};
use crate::config::panda::Panda;
use crate::models::{Edition, PandaLicense, PandaOrder, PandaTerms};

/// The session entry carrying a license key to the one page that shows it, encrypted: sessions may
/// be kept in a table as they are.
const KEY: &str = "panda_license_key";

/// Sends the browser to `page` with a key to show there this once.
pub fn reveal(page: String, key: &str, status: &str) -> laravel::Result<Redirect> {
    Ok(Redirect::to(page)
        .with("status", status)
        .with(KEY, crypt::encrypt_string(key)?))
}

/// The page with the key it was sent, if any. Not a prop: the browser keeps those in its history,
/// where Back would show the key again.
pub fn revealing(page: Page, session: &Session) -> laravel::Result<Page> {
    Ok(match session.get::<String>(KEY) {
        Some(encrypted) => page.flash("licenseKey", crypt::decrypt_string(&encrypted)?),
        None => page,
    })
}

/// The domain as typed into a form, which may leave it for later.
pub fn domain_from(typed: Option<&str>) -> laravel::Result<Option<String>> {
    let Some(typed) = typed.map(str::trim).filter(|typed| !typed.is_empty()) else {
        return Ok(None);
    };

    match panda_licenses::domain_of(typed) {
        Some(domain) => Ok(Some(domain)),
        None => invalid!(domain => "Tulis nama domain production, misalnya tokomaju.id. Alamat IP, domain lokal, dan \
                                    akhiran milik umum seperti co.id tidak bisa dipakai."),
    }
}

/// The terms the buyer ticked, which must be the ones in force.
async fn agreed(accepted: Option<bool>, version: Option<u64>) -> laravel::Result<PandaTerms> {
    if accepted != Some(true) {
        invalid!(accepted => "Setujui syarat dan ketentuannya dulu.");
    }
    let terms = panda_terms::current().await?;
    if version != Some(terms.id) {
        invalid!(accepted => "Syarat dan ketentuannya baru saja berubah. Muat ulang halaman ini dan baca lagi.");
    }

    Ok(terms)
}

fn page_of(license: &PandaLicense) -> String {
    format!("/panda-panel/licenses/{}", license.id)
}

/// What every page about buying needs to know.
async fn shop() -> laravel::Result<Value> {
    Ok(json!({
        "open": panda_orders::is_open(),
        "sandbox": !crate::midtrans::is_production(),
        "terms": panda_terms::current().await?.id,
        "periods": crate::actions::billing::PERIODS,
        "prices": {
            "single": panda_orders::price(Edition::Single),
            "saas": panda_orders::price(Edition::Saas),
        },
    }))
}

/// How to reach the seller, as far as that is filled in.
fn contact() -> Value {
    let settings = laravel::config().section::<Panda>().clone();

    json!({ "email": settings.seller_email, "phone": settings.seller_phone })
}

pub fn license_row(license: &PandaLicense) -> Value {
    json!({
        "id": license.id,
        "holderName": license.holder_name,
        "holderEmail": license.holder_email,
        "domain": license.domain,
        "keyHint": license.key_hint,
        "edition": license.edition,
        "standing": license.standing(),
        "startsAt": license.starts_at,
        "endsAt": license.ends_at,
        "revokedAt": license.revoked_at,
        "lastCheckedAt": license.last_checked_at,
        "lastCheckedHost": license.last_checked_host,
        "lastCheckedVersion": license.last_checked_version,
        "mismatchedAt": license.mismatched_at,
        "mismatchedHost": license.mismatched_host,
    })
}

pub fn order_row(order: &PandaOrder) -> Value {
    json!({
        "number": order.number,
        "licenseId": order.panda_license_id,
        "description": panda_terms::described(order),
        "domain": order.domain,
        "buyerName": order.buyer_name,
        "buyerEmail": order.buyer_email,
        "amount": order.amount,
        "status": order.status,
        "returnedAmount": order.returned_amount,
        "review": order.open_review(),
        "sandbox": order.sandbox,
        "payable": panda_orders::is_payable(order),
        "payableUntil": panda_orders::payable_until(order),
        "paymentType": order.payment_type,
        "paidAt": order.paid_at,
        "createdAt": order.created_at,
    })
}
