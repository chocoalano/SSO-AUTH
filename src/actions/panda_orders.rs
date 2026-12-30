//! Buying, renewing and upgrading Panda Panel licenses. A payment is applied once, to a license that
//! is still what the order was priced for; any other is kept for the operator to look at.

use laravel::db::{self, col};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::{Dates, Timestamp, ToSpan};
use laravel::validation::invalid;
use laravel::{mail, str, url};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::actions::billing::INVOICE_HOURS;
use crate::actions::panda_licenses::{self, Details};
use crate::actions::{panda_refunds, panda_terms};
use crate::config::billing::Billing;
use crate::config::panda::Panda;
use crate::mail::PandaNotice;
use crate::midtrans::{self, Outcome};
use crate::models::{
    AuditEvent, Edition, InvoiceStatus, OrderKind, PandaLicense, PandaOrder, PandaTerms, Review, Standing, User,
};

/// With less than this left, choosing the edition on the next renewal is what makes sense, and an
/// order made now could be paid after the license has ended.
const UPGRADE_DAYS: i64 = 2;
/// An unpaid order older than this is replaced rather than handed out again.
const REUSE_HOURS: i64 = 23;
/// Midtrans doesn't open a payment page for less.
const PAGE_MINUTES: i64 = 5;
/// How long a payment we weren't told about is still looked for.
const RECHECK_DAYS: i64 = 3;
/// How long an unpaid order outlives the account that made it.
const ABANDONED_DAYS: i64 = 7;

const UNPAID: [InvoiceStatus; 3] = [InvoiceStatus::Pending, InvoiceStatus::Expired, InvoiceStatus::Failed];

/// What a license costs per month, in rupiah.
pub fn price(edition: Edition) -> i64 {
    match edition {
        Edition::Single => 1_000_000,
        Edition::Saas => 3_000_000,
    }
}

/// Whether anything can be bought. Play money buys real keys, so never on the production server.
pub fn is_open() -> bool {
    let provider = laravel::config().section::<Billing>().provider.clone();
    if !provider.eq_ignore_ascii_case("midtrans") || !midtrans::is_configured() {
        return false;
    }

    if midtrans::is_production() {
        let settings = laravel::config().section::<Panda>().clone();
        settings.sales_open && settings.names_its_seller()
    } else {
        !laravel::config().app.env.is_production()
    }
}

/// The difference in price for the time that is left: whole calendar months, then days at a
/// thirtieth of a month each, so that a year comes to exactly twelve months.
pub fn upgrade_amount(now: Timestamp, ends_at: Timestamp) -> i64 {
    let mut months = 0_i64;
    while now.plus((months + 1).months()) <= ends_at {
        months += 1;
    }
    let seconds = ends_at.as_second() - now.plus(months.months()).as_second();
    let days = ((seconds.max(0) + 86_399) / 86_400).min(30);

    ((price(Edition::Saas) - price(Edition::Single)) * (months * 30 + days) + 29) / 30
}

/// What moving to SaaS costs right now, or `None` when the license can't.
pub fn upgrade_offer(license: &PandaLicense) -> Option<i64> {
    let now = laravel::now().timestamp();
    let has_time = license.ends_at >= now.plus(UPGRADE_DAYS.days());

    (license.edition == Edition::Single && license.standing() == Standing::Active && has_time)
        .then(|| upgrade_amount(now, license.ends_at))
}

pub struct Purchase {
    pub edition: Edition,
    pub domain: Option<String>,
    /// The person or company the license is for.
    pub name: String,
    pub months: i64,
}

/// An order for a new license, which is issued once it is paid.
pub async fn purchase(user: &User, wanted: Purchase, terms: &PandaTerms) -> laravel::Result<PandaOrder> {
    ensure_open()?;
    panda_licenses::ensure_offered(wanted.months)?;

    let raised = db::transaction(async |_| {
        lock_buyer(user.id).await?;
        if let Some(domain) = &wanted.domain
            && let Some(license) = panda_licenses::running_for(user.id, domain).await?
        {
            invalid!(domain => format!(
                "Domain ini sudah dicakup lisensi #{} milik Anda. Perpanjang lisensi itu saja.",
                license.id
            ));
        }
        let mut earlier =
            pending(PandaOrder::user_id.eq(Some(user.id)) & PandaOrder::kind.eq(OrderKind::Purchase)).await?;
        earlier.retain(|order| order.domain == wanted.domain);

        raise(
            user,
            Draft {
                kind: OrderKind::Purchase,
                license: None,
                edition: wanted.edition,
                domain: wanted.domain.clone(),
                months: wanted.months,
                amount: price(wanted.edition) * wanted.months,
                name: wanted.name.clone(),
            },
            terms,
            earlier,
        )
        .await
    })
    .await?;

    Ok(raised.call_off_replaced().await)
}

/// An order for more time. What the license is for can only be chosen again once it has ended.
pub async fn renew(
    user: &User,
    license: &PandaLicense,
    edition: Edition,
    months: i64,
    terms: &PandaTerms,
) -> laravel::Result<PandaOrder> {
    ensure_open()?;
    panda_licenses::ensure_offered(months)?;

    let raised = db::transaction(async |_| {
        lock_buyer(user.id).await?;
        let license = orderable(license.id).await?;
        if license.standing() == Standing::Active && license.edition != edition {
            invalid!(edition => "Varian baru bisa dipilih lagi setelah masa berlakunya habis.");
        }
        let earlier = pending(PandaOrder::panda_license_id.eq(Some(license.id))).await?;

        raise(
            user,
            Draft {
                kind: OrderKind::Renewal,
                edition,
                domain: license.domain.clone(),
                months,
                amount: price(edition) * months,
                name: license.holder_name.clone(),
                license: Some(license),
            },
            terms,
            earlier,
        )
        .await
    })
    .await?;

    Ok(raised.call_off_replaced().await)
}

/// An order for SaaS during the time already paid for.
pub async fn upgrade(user: &User, license: &PandaLicense, terms: &PandaTerms) -> laravel::Result<PandaOrder> {
    ensure_open()?;

    let raised = db::transaction(async |_| {
        lock_buyer(user.id).await?;
        let license = orderable(license.id).await?;
        let Some(amount) = upgrade_offer(&license) else {
            invalid!(order => format!(
                "Naik varian hanya untuk lisensi Single yang masih berlaku paling sedikit {UPGRADE_DAYS} hari. \
                 Setelah masa berlakunya habis, pilih SaaS saat memperpanjang."
            ));
        };
        let earlier = pending(PandaOrder::panda_license_id.eq(Some(license.id))).await?;

        raise(
            user,
            Draft {
                kind: OrderKind::Upgrade,
                edition: Edition::Saas,
                domain: license.domain.clone(),
                months: 0,
                amount,
                name: license.holder_name.clone(),
                license: Some(license),
            },
            terms,
            earlier,
        )
        .await
    })
    .await?;

    Ok(raised.call_off_replaced().await)
}

struct Draft {
    kind: OrderKind,
    license: Option<PandaLicense>,
    edition: Edition,
    domain: Option<String>,
    months: i64,
    amount: i64,
    name: String,
}

struct Raised {
    order: PandaOrder,
    replaced: Vec<PandaOrder>,
}

impl Raised {
    async fn call_off_replaced(self) -> PandaOrder {
        call_off(&self.replaced).await;

        self.order
    }
}

/// Writes the order, or returns the unpaid one that already says the same. Any other in `earlier` is
/// closed, so that the buyer has one thing to pay for each license.
async fn raise(user: &User, draft: Draft, terms: &PandaTerms, earlier: Vec<PandaOrder>) -> laravel::Result<Raised> {
    let fresh = laravel::now().minus(REUSE_HOURS.hours()).timestamp();
    let sandbox = !midtrans::is_production();
    let license_ends_at = draft
        .license
        .as_ref()
        .filter(|_| draft.kind == OrderKind::Upgrade)
        .map(|license| license.ends_at);
    let is_same = |order: &PandaOrder| {
        order.created_at > fresh
            && order.kind == draft.kind
            && order.edition == draft.edition
            && order.domain == draft.domain
            && order.license_ends_at == license_ends_at
            && order.months == draft.months
            && order.amount == draft.amount
            && order.buyer_name == draft.name
            && order.panda_terms_id == terms.id
            && order.sandbox == sandbox
    };
    if let Some(order) = earlier.iter().find(|order| is_same(order)) {
        return Ok(Raised {
            order: order.clone(),
            replaced: Vec::new(),
        });
    }
    close(&earlier).await?;

    let order = create!(PandaOrder {
        number: format!(
            "PANDA-{}-{}",
            laravel::now().in_tz("Asia/Jakarta")?.format("%Y%m%d"),
            str::random(10).to_uppercase()
        ),
        user_id: Some(user.id),
        panda_license_id: draft.license.as_ref().map(|license| license.id),
        panda_terms_id: terms.id,
        kind: draft.kind,
        status: InvoiceStatus::Pending,
        edition: draft.edition,
        domain: draft.domain,
        months: draft.months,
        monthly_amount: price(draft.edition),
        amount: draft.amount,
        license_ends_at: license_ends_at,
        buyer_name: draft.name,
        buyer_email: user.email.clone(),
        sandbox: sandbox,
    })
    .await?;
    AuditEvent::record_own(Some(user.id), "panda_order_created", target(&order)).await?;

    Ok(Raised {
        order,
        replaced: earlier,
    })
}

/// When an unpaid order stops being payable.
pub fn payable_until(order: &PandaOrder) -> Timestamp {
    order.created_at.plus(INVOICE_HOURS.hours())
}

pub fn is_payable(order: &PandaOrder) -> bool {
    order.status == InvoiceStatus::Pending
        && order.review.is_none()
        && order.sandbox != midtrans::is_production()
        && payable_until(order) > laravel::now().timestamp()
}

/// Where to send the buyer to pay. Midtrans would count a day from when they choose how to pay, so
/// it is told how long this order has left.
pub async fn payment_page(mut order: PandaOrder) -> laravel::Result<String> {
    ensure_open()?;
    if !is_payable(&order) {
        invalid!(order => "Tagihan ini sudah tidak bisa dibayar. Buat tagihan baru.");
    }
    if let Some(page) = &order.redirect_url {
        return Ok(page.clone());
    }
    let now = laravel::now();
    let minutes = (payable_until(&order).as_second() - now.timestamp().as_second()) / 60;
    if minutes < PAGE_MINUTES {
        invalid!(order => "Tagihan ini hampir kedaluwarsa. Buat tagihan baru.");
    }

    let transaction = json!({
        "transaction_details": { "order_id": order.number, "gross_amount": order.amount },
        "item_details": [{
            "id": format!("panda-panel-{}", if order.edition == Edition::Saas { "saas" } else { "single" }),
            "name": str::limit(&format!("Panda Panel: {}", panda_terms::described(&order)), 47),
            "price": order.amount,
            "quantity": 1,
        }],
        "customer_details": { "first_name": order.buyer_name, "email": order.buyer_email },
        "expiry": {
            "start_time": now.in_tz("Asia/Jakarta")?.format("%Y-%m-%d %H:%M:%S %z").to_string(),
            "unit": "minutes",
            "duration": minutes,
        },
        "page_expiry": { "unit": "minutes", "duration": minutes },
        "callbacks": { "finish": url::to(&page_of(&order)) },
    });

    match midtrans::open_payment_page(transaction).await {
        Ok(page) => {
            update!(order {
                redirect_url: Some(page.clone())
            })
            .await?;

            Ok(page)
        }
        Err(error) => {
            tracing::warn!(%error, order = order.number, "couldn't open a payment page");
            invalid!(order => "Midtrans tidak bisa dihubungi atau menolak permintaan. Coba lagi sebentar.");
        }
    }
}

/// Asks Midtrans how an order stands and applies the answer. Every way of learning about a payment
/// comes through here.
pub async fn sync(order: &PandaOrder) -> laravel::Result<()> {
    // Midtrans keeps its play money apart, so the other side doesn't know this order.
    if order.sandbox == midtrans::is_production() {
        return Ok(());
    }

    let outcome = midtrans::outcome(&order.number, order.amount).await.map_err(|error| {
        tracing::warn!(%error, order = order.number, "couldn't check a payment");
        laravel::abort(502)
    })?;

    match outcome {
        Outcome::Paid { method } => settle(order, method.as_deref()).await,
        Outcome::Mismatched { is_paid: true } => mismatched(order).await,
        Outcome::Reversed { in_full: true, .. } => reversed(order, Some(order.amount)).await,
        Outcome::Reversed { amount, .. } => {
            // The rest was paid all the same, which this may be the first we hear of.
            settle(order, None).await?;
            reversed(order, amount).await
        }
        Outcome::Expired => ended(order, InvoiceStatus::Expired).await,
        Outcome::Failed => ended(order, InvoiceStatus::Failed).await,
        Outcome::NotStarted if payable_until(order) <= laravel::now().timestamp() => {
            close(std::slice::from_ref(order)).await
        }
        Outcome::NotStarted | Outcome::Waiting | Outcome::Mismatched { .. } => Ok(()),
    }
}

/// Marks the order paid and gives what it is for, once however often we hear of the payment.
async fn settle(order: &PandaOrder, method: Option<&str>) -> laravel::Result<()> {
    let settled = db::transaction(async |_| {
        let mut order = held(order).await?;
        if !UNPAID.contains(&order.status) {
            return Ok(None);
        }
        update!(order {
            status: InvoiceStatus::Paid,
            payment_type: method.map(str::to_owned),
            paid_at: Some(laravel::now().timestamp()),
            review: None,
        })
        .await?;

        if let Some(review) = apply(&mut order).await? {
            update!(order { review: Some(review) }).await?;
        }
        AuditEvent::record_own(None, "panda_order_paid", target(&order)).await?;

        Ok(Some(order))
    })
    .await?;

    match settled {
        Some(order) if order.review.is_some() => announce_review(&order).await,
        Some(order) => {
            let detail = format!(
                "{} sudah aktif. Pembayaran {} untuk tagihan {} kami terima.",
                panda_terms::described(&order),
                panda_terms::rupiah(order.amount),
                order.number
            );
            tell_buyer(&order, "Pembayaran Panda Panel diterima", &detail, "Buka lisensi").await
        }
        None => Ok(()),
    }
}

/// Gives the buyer what they paid for, or says why it can't be given as it is.
async fn apply(order: &mut PandaOrder) -> laravel::Result<Option<Review>> {
    let Some(license_id) = order.panda_license_id else {
        return issue(order).await;
    };

    let mut license = PandaLicense::find_or_fail(license_id).await?;
    if license.revoked_at.is_some() {
        return Ok(Some(Review::Revoked));
    }
    if panda_refunds::open_for(license.id).await?.is_some() {
        return Ok(Some(Review::Refunding));
    }

    let is_running = license.standing() == Standing::Active;
    match order.kind {
        OrderKind::Upgrade => {
            let is_as_priced =
                is_running && license.edition == Edition::Single && Some(license.ends_at) == order.license_ends_at;
            if !is_as_priced {
                return Ok(Some(Review::Changed));
            }
        }
        _ => {
            if is_running && license.edition != order.edition {
                return Ok(Some(Review::Changed));
            }
            license = panda_licenses::extend(license, order.months).await?;
        }
    }
    update!(license { edition: order.edition }).await?;

    Ok(None)
}

async fn issue(order: &mut PandaOrder) -> laravel::Result<Option<Review>> {
    if let (Some(user_id), Some(domain)) = (order.user_id, &order.domain)
        && panda_licenses::running_for(user_id, domain).await?.is_some()
    {
        return Ok(Some(Review::Duplicate));
    }

    let details = Details {
        edition: order.edition,
        name: order.buyer_name.clone(),
        email: order.buyer_email.clone(),
        domain: order.domain.clone(),
    };
    let (mut license, _) = panda_licenses::issue(details, order.months).await?;
    update!(license { user_id: order.user_id }).await?;
    update!(order {
        panda_license_id: Some(license.id)
    })
    .await?;

    Ok(None)
}

/// Money came in, but not what was asked for.
async fn mismatched(order: &PandaOrder) -> laravel::Result<()> {
    let flagged = db::transaction(async |_| {
        let mut order = held(order).await?;
        if !UNPAID.contains(&order.status) || order.review.is_some() {
            return Ok(None);
        }
        update!(order {
            review: Some(Review::Mismatched)
        })
        .await?;
        AuditEvent::record_own(None, "panda_order_mismatched", target(&order)).await?;

        Ok(Some(order))
    })
    .await?;

    match flagged {
        Some(order) => announce_review(&order).await,
        None => Ok(()),
    }
}

/// Money went back, `returned` rupiah of it so far if that is known. Whether the license goes with it is
/// the operator's call, which a refund they are working on has already made.
async fn reversed(order: &PandaOrder, returned: Option<i64>) -> laravel::Result<()> {
    db::transaction(async |_| {
        let mut order = held(order).await?;
        let is_old_news = returned == Some(order.returned_amount);
        if order.status == InvoiceStatus::Refunded || is_old_news {
            return Ok(());
        }

        let returned = returned.unwrap_or(order.returned_amount);
        let was_paid = order.status == InvoiceStatus::Paid;
        if returned >= order.amount {
            update!(order {
                status: InvoiceStatus::Refunded,
                returned_amount: returned,
                review: was_paid.then_some(Review::Reversed),
            })
            .await?;
        } else {
            // One that is waiting for the operator anyway keeps the reason why.
            let review = order.review.unwrap_or(Review::Reversed);
            update!(order {
                returned_amount: returned,
                review: Some(review),
            })
            .await?;
        }

        AuditEvent::record_own(None, "panda_payment_reversed", target(&order)).await
    })
    .await
}

/// The payment won't come. For one that already had, such as a card payment cancelled before it was
/// settled, that means the money went back.
async fn ended(order: &PandaOrder, status: InvoiceStatus) -> laravel::Result<()> {
    let is_paid = PandaOrder::find_or_fail(order.id).await?.status == InvoiceStatus::Paid;
    if is_paid {
        return reversed(order, Some(order.amount)).await;
    }

    update!(PandaOrder::query().filter(PandaOrder::id.eq(order.id) & PandaOrder::status.eq(InvoiceStatus::Pending)) {
        status: status
    })
    .await?;

    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Resolution {
    /// The operator gave the buyer what the payment was for, or decided that nothing is owed.
    Handled,
    Returned,
}

/// Takes an order off the operator's list. Money that is kept has to be for some license, or its buyer
/// couldn't ask for it back later: `license_id` says which, for an order that never got one.
pub async fn resolve(
    order: &PandaOrder,
    resolution: Resolution,
    license_id: Option<u64>,
) -> laravel::Result<PandaOrder> {
    db::transaction(async |_| {
        if let Some(user_id) = order.user_id {
            lock_buyer(user_id).await?;
        }
        let given = match license_id.filter(|_| order.panda_license_id.is_none()) {
            Some(license_id) => Some(receiving(order, license_id).await?),
            None => None,
        };
        let mut order = held(order).await?;
        let Some(review) = order.review else {
            invalid!(resolution => "Pembayaran ini sudah ditangani.");
        };
        if order.panda_refund_id.is_some() {
            invalid!(resolution => "Pembayaran ini ikut dihitung dalam refund lisensinya. Selesaikan refund itu dulu.");
        }
        let status = match (resolution, review) {
            (Resolution::Returned, _) => InvoiceStatus::Refunded,
            (Resolution::Handled, Review::Mismatched) => InvoiceStatus::Paid,
            (Resolution::Handled, _) => order.status,
        };
        let license_id = order.panda_license_id.or(given.map(|license| license.id));
        if status == InvoiceStatus::Paid && license_id.is_none() {
            invalid!(license => "Pilih lisensi yang dibayar dengan uang ini.");
        }
        let paid_at = order.paid_at.unwrap_or_else(|| laravel::now().timestamp());

        update!(order {
            panda_license_id: license_id,
            status: status,
            paid_at: Some(paid_at),
            review: None,
        })
        .await?;

        Ok(order)
    })
    .await
}

/// The license an operator says a payment went to, held.
async fn receiving(order: &PandaOrder, license_id: u64) -> laravel::Result<PandaLicense> {
    if !licenses_for(order)
        .await?
        .iter()
        .any(|license| license.id == license_id)
    {
        invalid!(license => "Pilih lisensi milik pembeli ini.");
    }
    let license = panda_licenses::held(license_id).await?;
    if panda_refunds::open_for(license.id).await?.is_some() {
        invalid!(license => "Refund lisensi itu sedang diproses.");
    }

    Ok(license)
}

/// The licenses that whoever paid for an order holds, whether or not they have opened them yet.
pub async fn licenses_for(order: &PandaOrder) -> laravel::Result<Vec<PandaLicense>> {
    let email = &order.buyer_email;
    let mut theirs = PandaLicense::user_id.is_null() & db::raw!("lower(holder_email) = lower({email})");
    if let Some(user_id) = order.user_id {
        theirs |= PandaLicense::user_id.eq(Some(user_id));
    }

    PandaLicense::query()
        .filter(PandaLicense::revoked_at.is_null() & theirs)
        .order_by(PandaLicense::id.desc())
        .get()
        .await
}

/// The orders that the operator has to look at.
pub fn awaits_review() -> db::Condition {
    PandaOrder::review.is_not_null() & PandaOrder::panda_refund_id.is_null()
}

/// Looks for payments that no notification told us about, also on orders that were closed or
/// replaced, and clears away what nobody will pay. Returns how many it asked Midtrans about.
pub async fn reconcile() -> laravel::Result<usize> {
    let now = laravel::now();
    let open = PandaOrder::query()
        .filter(
            PandaOrder::status.is_in(UNPAID)
                & PandaOrder::redirect_url.is_not_null()
                & PandaOrder::created_at.gt(now.minus(RECHECK_DAYS.days()).timestamp()),
        )
        .get()
        .await?;
    for order in &open {
        // One that Midtrans can't answer for now must not keep the others waiting.
        if let Err(error) = sync(order).await {
            tracing::warn!(%error, order = order.number, "couldn't reconcile an order");
        }
    }

    update!(PandaOrder::query().filter(
        PandaOrder::status.eq(InvoiceStatus::Pending)
            & PandaOrder::redirect_url.is_null()
            & PandaOrder::created_at.le(now.minus(INVOICE_HOURS.hours()).timestamp())
    ) {
        status: InvoiceStatus::Expired
    })
    .await?;
    PandaOrder::query()
        .filter(
            PandaOrder::user_id.is_null()
                & PandaOrder::status.is_in(UNPAID)
                & PandaOrder::review.is_null()
                & PandaOrder::created_at.lt(now.minus(ABANDONED_DAYS.days()).timestamp()),
        )
        .delete()
        .await?;

    Ok(open.len())
}

/// Closes what is still unpaid for a license, returning it to be called off at Midtrans too.
pub async fn close_for(license_id: u64) -> laravel::Result<Vec<PandaOrder>> {
    let open = pending(PandaOrder::panda_license_id.eq(Some(license_id))).await?;
    close(&open).await?;

    Ok(open)
}

/// The same for everything an account that is going away hasn't paid. Its licenses are held first, as
/// they are wherever an order for one is applied.
pub async fn close_of(user: &User) -> laravel::Result<Vec<PandaOrder>> {
    PandaLicense::query()
        .filter(PandaLicense::user_id.eq(Some(user.id)))
        .order_by(PandaLicense::id.asc())
        .lock_for_update()
        .get()
        .await?;
    let open = pending(PandaOrder::user_id.eq(Some(user.id))).await?;
    close(&open).await?;

    Ok(open)
}

/// Keeps closed orders from being paid after all. When that fails the payment is still dealt with,
/// so it is only worth a line in the log.
pub async fn call_off(orders: &[PandaOrder]) {
    for order in orders {
        let Some(page) = &order.redirect_url else {
            continue;
        };
        if let Err(error) = midtrans::call_off(&order.number, page).await {
            tracing::warn!(%error, order = order.number, "couldn't call off an order");
        }
    }
}

/// The orders this buyer paid for a license and hasn't had back, with the kind of money in use now.
pub async fn paid_by(user_id: u64, license_id: u64) -> laravel::Result<Vec<PandaOrder>> {
    PandaOrder::query()
        .filter(
            PandaOrder::user_id.eq(Some(user_id))
                & PandaOrder::panda_license_id.eq(Some(license_id))
                & PandaOrder::status.eq(InvoiceStatus::Paid)
                & PandaOrder::sandbox.eq(!midtrans::is_production()),
        )
        .order_by(PandaOrder::id.asc())
        .get()
        .await
}

/// Marks these payments as the ones that a refund gives back.
pub async fn give_back(orders: &[PandaOrder], refund_id: u64) -> laravel::Result<()> {
    let ids: Vec<u64> = orders.iter().map(|order| order.id).collect();
    update!(PandaOrder::query().filter(PandaOrder::id.is_in(ids)) {
        panda_refund_id: Some(refund_id)
    })
    .await?;

    Ok(())
}

/// A refund that isn't being sent after all lets go of its payments, and what happened to them
/// meanwhile is the operator's to look at again.
pub async fn keep(refund_id: u64) -> laravel::Result<()> {
    update!(PandaOrder::query().filter(PandaOrder::panda_refund_id.eq(Some(refund_id))) {
        panda_refund_id: None
    })
    .await?;

    Ok(())
}

/// The refund is done, and with it everything there was to look at.
pub async fn given_back(refund_id: u64) -> laravel::Result<()> {
    update!(PandaOrder::query().filter(PandaOrder::panda_refund_id.eq(Some(refund_id))) {
        status: InvoiceStatus::Refunded,
        review: None,
    })
    .await?;

    Ok(())
}

/// Whether they ever paid for something, which stays on record after their account.
pub async fn has_paid(user: &User) -> laravel::Result<bool> {
    PandaOrder::query()
        .filter(PandaOrder::user_id.eq(Some(user.id)) & PandaOrder::paid_at.is_not_null())
        .exists()
        .await
}

/// How an order is named in the audit trail, with its license's number once it has one.
pub fn target(order: &PandaOrder) -> String {
    match order.panda_license_id {
        Some(license_id) => format!("{} · #{license_id}", order.number),
        None => order.number.clone(),
    }
}

pub fn page_of(order: &PandaOrder) -> String {
    format!("/panda-panel/orders/{}", order.number)
}

fn ensure_open() -> laravel::Result<()> {
    if !is_open() {
        invalid!(order => "Pembelian belum dibuka.");
    }

    Ok(())
}

/// The license, held until the order for it is written.
async fn orderable(license_id: u64) -> laravel::Result<PandaLicense> {
    let license = panda_licenses::held(license_id).await?;
    if license.revoked_at.is_some() {
        invalid!(order => "Lisensi ini sudah dicabut.");
    }
    if panda_refunds::open_for(license.id).await?.is_some() {
        invalid!(order => "Refund lisensi ini sedang diproses.");
    }

    Ok(license)
}

async fn pending(of: impl Into<db::Condition>) -> laravel::Result<Vec<PandaOrder>> {
    PandaOrder::query()
        .filter(of.into() & PandaOrder::status.eq(InvoiceStatus::Pending))
        .get()
        .await
}

async fn close(orders: &[PandaOrder]) -> laravel::Result<()> {
    let ids: Vec<u64> = orders.iter().map(|order| order.id).collect();
    update!(PandaOrder::query().filter(PandaOrder::id.is_in(ids) & PandaOrder::status.eq(InvoiceStatus::Pending)) {
        status: InvoiceStatus::Expired
    })
    .await?;

    Ok(())
}

/// The order as it is now, held along with what it changes. The license or the buyer comes first, as
/// it does where orders are made, so that the two never wait for each other.
async fn held(order: &PandaOrder) -> laravel::Result<PandaOrder> {
    match (order.panda_license_id, order.user_id) {
        (Some(license_id), _) => {
            panda_licenses::held(license_id).await?;
        }
        (None, Some(user_id)) => lock_buyer(user_id).await?,
        (None, None) => {}
    }

    PandaOrder::query()
        .filter(PandaOrder::id.eq(order.id))
        .lock_for_update()
        .first()
        .await?
        .or_abort(404)
}

pub async fn lock_buyer(user_id: u64) -> laravel::Result<()> {
    db::table("users")
        .filter(col("id").eq(user_id))
        .lock_for_update()
        .value::<u64>("id")
        .await?;

    Ok(())
}

async fn announce_review(order: &PandaOrder) -> laravel::Result<()> {
    let detail = format!(
        "Pembayaran untuk tagihan {} kami terima, tetapi belum bisa diterapkan otomatis. Kami memeriksanya, lalu \
         menerapkannya atau mengembalikan uangnya. Anda tidak perlu membayar lagi.",
        order.number
    );

    tell_buyer(
        order,
        "Pembayaran Panda Panel sedang diperiksa",
        &detail,
        "Lihat tagihan",
    )
    .await
}

async fn tell_buyer(order: &PandaOrder, headline: &str, detail: &str, action: &str) -> laravel::Result<()> {
    let buyer = match order.user_id {
        Some(user_id) => User::find(user_id).await?,
        None => None,
    };
    let page = match order.panda_license_id.filter(|_| order.review.is_none()) {
        Some(license_id) => format!("/panda-panel/licenses/{license_id}"),
        None => page_of(order),
    };

    mail::to(buyer.map_or_else(|| order.buyer_email.clone(), |buyer| buyer.email))
        .queue(PandaNotice {
            app_name: laravel::config().app.name.clone(),
            headline: headline.to_owned(),
            name: order.buyer_name.clone(),
            detail: detail.to_owned(),
            action: action.to_owned(),
            url: url::to(&page),
        })
        .await
}
