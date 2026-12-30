//! Giving buyers of a Panda Panel license their money back. The operator sends it outside this
//! system, since Midtrans can't return bank transfers, and says here when it is done.

use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::{Dates, Timestamp, ToSpan};
use laravel::validation::invalid;
use laravel::{db, mail, url};

use crate::actions::panda_terms::rupiah;
use crate::actions::{panda_licenses, panda_orders};
use crate::config::panda::Panda;
use crate::mail::PandaNotice;
use crate::models::{BankAccount, OrderKind, PandaLicense, PandaOrder, PandaRefund, RefundStatus, User};

/// How long after paying for a license no reason is needed.
pub const REFUND_DAYS: i64 = 14;

/// What a buyer can ask back for a license.
#[derive(Debug, PartialEq)]
pub struct Offer {
    /// Everything they paid for it and didn't get back yet.
    pub amount: i64,
    /// Until when no reason is needed. `None` when one is.
    pub by_right_until: Option<Timestamp>,
}

/// `None` when the buyer paid nothing for the license, or already has it all back.
pub async fn offer(user: &User, license: &PandaLicense) -> laravel::Result<Option<Offer>> {
    let paid = panda_orders::paid_by(user.id, license.id).await?;
    if paid.is_empty() {
        return Ok(None);
    }
    let until = paid
        .iter()
        .find(|order| order.kind == OrderKind::Purchase)
        .and_then(|order| order.paid_at)
        .map(|paid_at| paid_at.plus(REFUND_DAYS.days()))
        .filter(|until| *until > laravel::now().timestamp());
    let by_right_until = match until {
        Some(until) if !has_used_right(user).await? => Some(until),
        _ => None,
    };

    Ok(Some(Offer {
        amount: paid.iter().map(PandaOrder::kept).sum(),
        by_right_until,
    }))
}

/// Once for each buyer, whom a new account with the same address doesn't make another.
async fn has_used_right(user: &User) -> laravel::Result<bool> {
    let email = &user.email;

    PandaRefund::query()
        .filter(
            PandaRefund::by_right.eq(true)
                & PandaRefund::status.is_in([
                    RefundStatus::Requested,
                    RefundStatus::Processing,
                    RefundStatus::Completed,
                ])
                & (PandaRefund::user_id.eq(Some(user.id)) | db::raw!("lower(buyer_email) = lower({email})")),
        )
        .exists()
        .await
}

pub async fn request(
    user: &User,
    license: &PandaLicense,
    account: &BankAccount,
    reason: Option<&str>,
) -> laravel::Result<PandaRefund> {
    let destination = serde_json::to_string(account)?;

    let (refund, unpaid) = db::transaction(async |_| {
        // Held along with the license, or two requests for two licenses could both use the right.
        panda_orders::lock_buyer(user.id).await?;
        let license = panda_licenses::held(license.id).await?;
        if open_for(license.id).await?.is_some() {
            invalid!(refund => "Refund lisensi ini sudah diajukan.");
        }
        let Some(offer) = offer(user, &license).await? else {
            invalid!(refund => "Tidak ada pembayaran Anda yang bisa dikembalikan untuk lisensi ini.");
        };
        let by_right = offer.by_right_until.is_some();
        let reason = reason.map(str::trim).filter(|reason| !reason.is_empty());
        if !by_right && reason.is_none_or(|reason| reason.chars().count() < 10) {
            invalid!(reason => "Jelaskan apa yang cacat atau tidak sesuai, paling sedikit 10 karakter.");
        }

        let refund = create!(PandaRefund {
            panda_license_id: license.id,
            user_id: Some(user.id),
            buyer_email: user.email.clone(),
            by_right: by_right,
            reason: reason.map(str::to_owned),
            destination: Some(destination.clone()),
            status: RefundStatus::Requested,
        })
        .await?;

        Ok((refund, panda_orders::close_for(license.id).await?))
    })
    .await?;
    panda_orders::call_off(&unpaid).await;
    tell_seller(license, &refund).await?;

    Ok(refund)
}

/// Corrects where the money should go, while nobody is sending it yet.
pub async fn correct(refund: &PandaRefund, account: &BankAccount) -> laravel::Result<()> {
    let destination = serde_json::to_string(account)?;

    db::transaction(async |_| {
        let mut refund = held(refund, &[RefundStatus::Requested]).await?;

        update!(refund {
            destination: Some(destination.clone()),
            note: None,
        })
        .await
    })
    .await
}

pub async fn withdraw(refund: &PandaRefund) -> laravel::Result<()> {
    db::transaction(async |_| {
        let mut refund = held(refund, &[RefundStatus::Requested]).await?;

        update!(refund {
            status: RefundStatus::Withdrawn,
            destination: None,
            decided_at: Some(laravel::now().timestamp()),
        })
        .await
    })
    .await
}

/// The operator is about to send the money. From here on the buyer can't take the request back, or
/// they could keep both the money and the key. What is owed, and for which payments, is written down
/// now: Midtrans may report the money as returned before the operator does, and a payment that comes in
/// from here on is not part of it.
pub async fn begin(refund: &PandaRefund) -> laravel::Result<()> {
    db::transaction(async |_| {
        panda_licenses::held(refund.panda_license_id).await?;
        let mut refund = held(refund, &[RefundStatus::Requested]).await?;
        let paid = paid_for(&refund).await?;
        let owed: i64 = paid.iter().map(PandaOrder::kept).sum();
        panda_orders::give_back(&paid, refund.id).await?;

        update!(refund {
            status: RefundStatus::Processing,
            amount: Some(owed),
            note: None,
        })
        .await
    })
    .await
}

async fn paid_for(refund: &PandaRefund) -> laravel::Result<Vec<PandaOrder>> {
    match refund.user_id {
        Some(user_id) => panda_orders::paid_by(user_id, refund.panda_license_id).await,
        None => Ok(Vec::new()),
    }
}

/// The money couldn't be sent there, so the buyer is asked for another bank account.
pub async fn send_back(refund: &PandaRefund, note: &str) -> laravel::Result<()> {
    let refund = db::transaction(async |_| {
        panda_licenses::held(refund.panda_license_id).await?;
        let mut refund = held(refund, &[RefundStatus::Processing]).await?;
        panda_orders::keep(refund.id).await?;
        update!(refund {
            status: RefundStatus::Requested,
            note: Some(note.to_owned()),
        })
        .await?;

        Ok(refund)
    })
    .await?;

    let detail = format!("Refund belum bisa kami kirim: {note} Betulkan rekening tujuannya di halaman lisensi.");
    tell_buyer(&refund, "Rekening refund perlu dibetulkan", &detail).await
}

/// The money is sent: ends the license along with everything that was paid for it. `sent` is how much
/// went back, which only matters when the buyer wasn't owed all of it.
pub async fn complete(refund: &PandaRefund, sent: Option<i64>) -> laravel::Result<()> {
    let refund = db::transaction(async |_| {
        let license = panda_licenses::held(refund.panda_license_id).await?;
        let mut refund = held(refund, &[RefundStatus::Processing]).await?;
        let owed = refund.amount.unwrap_or_default();
        let amount = match sent {
            Some(sent) if !refund.by_right && owed > 0 => sent,
            _ => owed,
        };
        // Nothing is left to send when Midtrans returned it all before the operator began.
        if owed > 0 && !(1..=owed).contains(&amount) {
            invalid!(amount => format!("Isi jumlah yang dikembalikan, paling banyak {}.", rupiah(owed)));
        }

        panda_orders::given_back(refund.id).await?;
        update!(refund {
            status: RefundStatus::Completed,
            amount: Some(amount),
            destination: None,
            note: None,
            decided_at: Some(laravel::now().timestamp()),
        })
        .await?;
        panda_licenses::revoke(license).await?;

        Ok(refund)
    })
    .await?;

    let sent = match refund.amount.unwrap_or_default() {
        0 => "Uang Anda sudah dikembalikan lewat Midtrans.".to_owned(),
        amount => format!("{} sudah kami kirim.", rupiah(amount)),
    };
    let detail = format!(
        "{sent} Lisensinya berakhir, dan panel yang memakainya di production terkunci pada pengecekan berikutnya."
    );
    tell_buyer(&refund, "Refund Panda Panel selesai", &detail).await
}

pub async fn reject(refund: &PandaRefund, note: &str) -> laravel::Result<()> {
    let refund = db::transaction(async |_| {
        panda_licenses::held(refund.panda_license_id).await?;
        let mut refund = held(refund, &[RefundStatus::Requested, RefundStatus::Processing]).await?;
        if refund.by_right {
            invalid!(refund => "Refund ini haknya pembeli dan tidak bisa ditolak.");
        }
        panda_orders::keep(refund.id).await?;
        update!(refund {
            status: RefundStatus::Rejected,
            note: Some(note.to_owned()),
            destination: None,
            decided_at: Some(laravel::now().timestamp()),
        })
        .await?;

        Ok(refund)
    })
    .await?;

    let detail = format!("Permintaan refund Anda kami tolak: {note} Lisensinya tetap berlaku seperti semula.");
    tell_buyer(&refund, "Refund Panda Panel ditolak", &detail).await
}

pub async fn open_for(license_id: u64) -> laravel::Result<Option<PandaRefund>> {
    PandaRefund::query()
        .filter(PandaRefund::panda_license_id.eq(license_id) & is_open())
        .first()
        .await
}

pub async fn has_open(user: &User) -> laravel::Result<bool> {
    PandaRefund::query()
        .filter(PandaRefund::user_id.eq(Some(user.id)) & is_open())
        .exists()
        .await
}

pub fn is_open() -> db::Condition {
    PandaRefund::status.is_in([RefundStatus::Requested, RefundStatus::Processing])
}

/// Where the money goes, for whoever is about to send it.
pub fn destination(refund: &PandaRefund) -> Option<BankAccount> {
    let stored = refund.destination.as_ref()?;

    serde_json::from_str(stored).ok()
}

/// The refund as it is now, held, if it is still in one of the `expected` states.
async fn held(refund: &PandaRefund, expected: &[RefundStatus]) -> laravel::Result<PandaRefund> {
    let refund = PandaRefund::query()
        .filter(PandaRefund::id.eq(refund.id))
        .lock_for_update()
        .first()
        .await?
        .or_abort(404)?;
    if !expected.contains(&refund.status) {
        invalid!(refund => match refund.status {
            RefundStatus::Processing => "Refund ini sedang dikirim, jadi tidak bisa diubah lagi.",
            RefundStatus::Requested => "Tekan Proses dulu sebelum mengirim uangnya.",
            _ => "Refund ini sudah selesai.",
        });
    }

    Ok(refund)
}

async fn tell_seller(license: &PandaLicense, refund: &PandaRefund) -> laravel::Result<()> {
    let Some(seller) = laravel::config().section::<Panda>().seller_email.clone() else {
        return Ok(());
    };

    mail::to(seller)
        .queue(PandaNotice {
            app_name: laravel::config().app.name.clone(),
            headline: "Permintaan refund Panda Panel".to_owned(),
            name: "penjual".to_owned(),
            detail: format!(
                "{} meminta refund lisensi #{}{}. Uangnya perlu dikirim paling lama 7 hari kerja.",
                license.holder_name,
                license.id,
                if refund.by_right {
                    " tanpa alasan, dalam 14 hari pertama"
                } else {
                    ""
                }
            ),
            action: "Buka lisensi".to_owned(),
            url: url::to(&format!("/superadmin/panda-licenses/{}", license.id)),
        })
        .await
}

async fn tell_buyer(refund: &PandaRefund, headline: &str, detail: &str) -> laravel::Result<()> {
    let license = PandaLicense::find_or_fail(refund.panda_license_id).await?;
    let buyer = match refund.user_id {
        Some(user_id) => User::find(user_id).await?,
        None => None,
    };

    mail::to(buyer.map_or_else(|| refund.buyer_email.clone(), |buyer| buyer.email))
        .queue(PandaNotice {
            app_name: laravel::config().app.name.clone(),
            headline: headline.to_owned(),
            name: license.holder_name.clone(),
            detail: detail.to_owned(),
            action: "Buka lisensi".to_owned(),
            url: url::to(&format!("/panda-panel/licenses/{}", license.id)),
        })
        .await
}
