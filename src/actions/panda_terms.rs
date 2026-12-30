//! The terms a Panda Panel license is sold under, and each order's copy of them.

use laravel::model::create;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::view::View;
use serde::Serialize;
use serde_json::json;

use crate::actions::billing::INVOICE_HOURS;
use crate::actions::oauth::fingerprint;
use crate::actions::panda_licenses::{DOMAIN_DAYS, RETURN_DAYS};
use crate::actions::panda_orders::price;
use crate::actions::panda_refunds::REFUND_DAYS;
use crate::config::panda::Panda;
use crate::models::{Edition, InvoiceStatus, OrderKind, PandaOrder, PandaTerms};

#[derive(Serialize)]
struct Seller {
    name: String,
    address: String,
    email: String,
    phone: String,
}

fn seller() -> Seller {
    let settings = laravel::config().section::<Panda>().clone();
    let told = |value: Option<String>| value.unwrap_or_else(|| "(belum diisi)".to_owned());

    Seller {
        name: told(settings.seller_name),
        address: told(settings.seller_address),
        email: told(settings.seller_email),
        phone: told(settings.seller_phone),
    }
}

/// The terms as they read now. The same text is the same version, however often it is asked for.
pub async fn current() -> laravel::Result<PandaTerms> {
    let body = rendered(view(
        "panda.terms",
        data! {
            seller => seller(),
            prices => json!({ "single": rupiah(price(Edition::Single)), "saas": rupiah(price(Edition::Saas)) }),
            order_hours => INVOICE_HOURS,
            domain_days => DOMAIN_DAYS,
            return_days => RETURN_DAYS,
            refund_days => REFUND_DAYS,
        },
    ))?;
    let hash = fingerprint(&body);

    PandaTerms::first_or_create(
        PandaTerms::hash.eq(&hash),
        create!(PandaTerms {
            hash: hash.clone(),
            body
        }),
    )
    .await
}

/// What the buyer agreed to with this order, as a page of its own to keep.
pub async fn contract(order: &PandaOrder) -> laravel::Result<String> {
    let terms = PandaTerms::find_or_fail(order.panda_terms_id).await?;
    let on = |moment: Timestamp| -> laravel::Result<String> {
        Ok(moment.in_tz("Asia/Jakarta")?.format("%d-%m-%Y %H:%M WIB").to_string())
    };
    let payment = match (order.status, order.paid_at) {
        (InvoiceStatus::Refunded, _) => "Dikembalikan".to_owned(),
        (_, Some(paid_at)) => format!("Lunas {}", on(paid_at)?),
        _ => "Belum dibayar".to_owned(),
    };

    rendered(view(
        "panda.contract",
        data! {
            order => json!({
                "number": order.number,
                "date": on(order.created_at)?,
                "buyer_name": order.buyer_name,
                "buyer_email": order.buyer_email,
                "description": described(order),
                "domain": order.domain.as_deref().unwrap_or("Belum ditentukan"),
                "amount": rupiah(order.amount),
                "payment": payment,
                "sandbox": order.sandbox,
            }),
            terms => terms.body,
        },
    ))
}

/// What an order is for, in the words of a receipt.
pub fn described(order: &PandaOrder) -> String {
    let edition = match order.edition {
        Edition::Single => "Single",
        Edition::Saas => "SaaS",
    };

    match order.kind {
        OrderKind::Purchase => format!("Lisensi {edition}, {} bulan", order.months),
        OrderKind::Renewal => format!("Perpanjangan {edition}, {} bulan", order.months),
        OrderKind::Upgrade => "Naik dari Single ke SaaS untuk sisa masa berlaku".to_owned(),
    }
}

/// An amount as people here write it, such as `Rp 1.000.000`.
pub fn rupiah(amount: i64) -> String {
    let digits = amount.abs().to_string();
    let mut grouped = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push('.');
        }
        grouped.push(digit);
    }

    format!("Rp {}{grouped}", if amount < 0 { "-" } else { "" })
}

fn rendered(view: View) -> laravel::Result<String> {
    Ok(view.render()?.into_string())
}
