use laravel::db::{self, col};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::{Dates, Timestamp, ToSpan};
use laravel::validation::invalid;
use serde_json::{Value, json};

use crate::actions::tenants;
use crate::config::billing::Billing;
use crate::midtrans;
use crate::models::{
    AppPrice, AuditEvent, BusinessApp, Invoice, InvoiceLine, InvoiceStatus, Subscription, Tenant, TenantApplication,
    User,
};
use crate::support::catalog::Catalog;

/// How long an application stays open after its paid time ends.
pub const GRACE_DAYS: i64 = 7;
pub const PERIODS: [i64; 4] = [1, 3, 6, 12];
/// Midtrans gives a payment page a day.
const INVOICE_HOURS: i64 = 24;

/// Whether anything is charged for at all.
pub fn enforced() -> bool {
    laravel::config().section::<Billing>().payments_enabled
}

pub fn can_pay() -> bool {
    let provider = laravel::config().section::<Billing>().provider.clone();

    enforced() && provider.eq_ignore_ascii_case("midtrans") && midtrans::is_configured()
}

/// Monthly prices by application code, empty while nothing is charged for.
pub async fn prices() -> laravel::Result<Vec<(String, i64)>> {
    if !enforced() {
        return Ok(Vec::new());
    }

    Ok(AppPrice::query()
        .get()
        .await?
        .into_iter()
        .map(|price| (price.app_code.clone(), price.monthly_amount))
        .collect())
}

pub fn price_of(prices: &[(String, i64)], code: &str) -> Option<i64> {
    prices
        .iter()
        .find(|(priced, _)| priced == code)
        .map(|(_, amount)| *amount)
}

/// Sets what an application costs; zero makes it free again. Tenants already using it get the grace
/// period to pay rather than being shut out on the spot.
pub async fn set_price(code: &str, monthly_amount: i64) -> laravel::Result<()> {
    let existing = AppPrice::first_where(AppPrice::app_code.eq(code)).await?;

    if monthly_amount <= 0 {
        if let Some(price) = existing {
            price.delete().await?;
        }

        return Ok(());
    }

    match existing {
        Some(mut price) => {
            update!(price {
                monthly_amount: monthly_amount
            })
            .await?;
        }
        None => {
            create!(AppPrice {
                app_code: code,
                monthly_amount: monthly_amount,
            })
            .await?;
            start_grace(code).await?;
        }
    }

    Ok(())
}

async fn start_grace(code: &str) -> laravel::Result<()> {
    let users: Vec<u64> = TenantApplication::query()
        .filter(TenantApplication::app_code.eq(code) & TenantApplication::disabled_at.is_null())
        .pluck(TenantApplication::tenant_id)
        .await?;
    let now = laravel::now().timestamp();

    for tenant_id in users {
        match subscription(tenant_id, code).await? {
            Some(mut paid) if paid.ends_at < now => {
                update!(paid { ends_at: now }).await?;
            }
            Some(_) => {}
            None => {
                create!(Subscription {
                    tenant_id: tenant_id,
                    app_code: code,
                    ends_at: now,
                })
                .await?;
            }
        }
    }

    Ok(())
}

/// The applications among these that the tenant may not use until it pays.
pub async fn lapsed(tenant_id: u64, apps: &[&BusinessApp]) -> laravel::Result<Vec<String>> {
    let prices = prices().await?;
    let cutoff = laravel::now().minus(GRACE_DAYS.days()).timestamp();
    let mut lapsed = Vec::new();

    for app in apps {
        if price_of(&prices, &app.code).is_none() {
            continue;
        }
        if subscription(tenant_id, &app.code)
            .await?
            .is_none_or(|paid| paid.ends_at < cutoff)
        {
            lapsed.push(app.code.clone());
        }
    }

    Ok(lapsed)
}

/// What installing an application would charge for: the priced steps with no paid time left.
pub async fn owed(tenant: &Tenant, app: &BusinessApp) -> laravel::Result<Vec<(String, i64)>> {
    let prices = prices().await?;
    let now = laravel::now().timestamp();
    let mut owed = Vec::new();

    for step in Catalog::load().await?.plan_for(app) {
        let Some(amount) = price_of(&prices, &step.code) else {
            continue;
        };
        if subscription(tenant.id, &step.code)
            .await?
            .is_none_or(|paid| paid.ends_at <= now)
        {
            owed.push((step.code.clone(), amount));
        }
    }

    Ok(owed)
}

/// Every priced application the tenant uses, for paying further ahead.
async fn renewable(tenant: &Tenant) -> laravel::Result<Vec<(String, i64)>> {
    let prices = prices().await?;

    Ok(tenants::requested_applications(tenant)
        .await?
        .into_iter()
        .filter_map(|(app, _)| Some((app.code.clone(), price_of(&prices, &app.code)?)))
        .collect())
}

/// An invoice to install `app`, or without one to renew everything. Asking twice returns the same
/// unpaid invoice.
pub async fn invoice(tenant: &Tenant, actor: &User, app: Option<&str>, months: i64) -> laravel::Result<Invoice> {
    if !PERIODS.contains(&months) {
        invalid!(months => "Pilih 1, 3, 6, atau 12 bulan.");
    }
    let apps = Catalog::load().await?;
    let target = match app {
        Some(code) => Some(apps.find(code).or_abort(404)?),
        None => None,
    };
    let lines = match target {
        Some(app) => owed(tenant, app).await?,
        None => renewable(tenant).await?,
    };
    if lines.is_empty() {
        invalid!(billing => "Tidak ada yang perlu dibayar.");
    }
    let amount = lines.iter().map(|(_, monthly)| monthly * months).sum::<i64>();
    let code = target.map(|app| app.code.clone());

    db::transaction(async |_| {
        lock(tenant.id).await?;

        let fresh = laravel::now().minus(INVOICE_HOURS.hours()).timestamp();
        let waiting = Invoice::query()
            .filter(
                Invoice::tenant_id.eq(tenant.id)
                    & Invoice::status.eq(InvoiceStatus::Pending)
                    & Invoice::months.eq(months)
                    & Invoice::amount.eq(amount),
            )
            .get()
            .await?;
        for invoice in waiting {
            let billed: Vec<String> = lines_of(&invoice)
                .await?
                .into_iter()
                .map(|line| line.app_code.clone())
                .collect();
            if invoice.created_at > fresh
                && invoice.app_code == code
                && billed.iter().eq(lines.iter().map(|(code, _)| code))
            {
                return Ok(invoice);
            }
        }

        let number = format!(
            "{}-{}-{}",
            number_prefix(),
            laravel::now().format("%Y%m%d"),
            laravel::str::random(10).to_uppercase()
        );
        let invoice = create!(Invoice {
            tenant_id: tenant.id,
            number: number,
            status: InvoiceStatus::Pending,
            app_code: code.clone(),
            months: months,
            amount: amount,
        })
        .await?;

        for (app_code, monthly_amount) in &lines {
            create!(InvoiceLine {
                invoice_id: invoice.id,
                app_code: app_code.clone(),
                monthly_amount: *monthly_amount,
            })
            .await?;
        }
        AuditEvent::record_change(actor, tenant, "invoice_created", invoice.number.clone()).await?;

        Ok(invoice)
    })
    .await
}

pub async fn lines_of(invoice: &Invoice) -> laravel::Result<Vec<InvoiceLine>> {
    InvoiceLine::query()
        .filter(InvoiceLine::invoice_id.eq(invoice.id))
        .order_by(InvoiceLine::id.asc())
        .get()
        .await
}

/// Where to send the customer to pay. Midtrans takes an order ID once, so the page is kept.
pub async fn payment_page(tenant: &Tenant, payer: &User, mut invoice: Invoice) -> laravel::Result<String> {
    if invoice.status != InvoiceStatus::Pending {
        invalid!(billing => "Tagihan ini sudah tidak bisa dibayar.");
    }
    if !can_pay() {
        invalid!(billing => "Pembayaran belum dikonfigurasi.");
    }
    if let Some(url) = &invoice.redirect_url {
        return Ok(url.clone());
    }

    let items: Vec<Value> = lines_of(&invoice)
        .await?
        .iter()
        .map(|line| {
            json!({
                "id": line.app_code,
                "name": format!("{} per bulan", line.app_code),
                "price": line.monthly_amount,
                "quantity": invoice.months,
            })
        })
        .collect();
    let transaction = json!({
        "transaction_details": { "order_id": invoice.number, "gross_amount": invoice.amount },
        "item_details": items,
        "customer_details": { "first_name": payer.name, "email": payer.email },
        "expiry": { "unit": "hours", "duration": INVOICE_HOURS },
        "callbacks": {
            "finish": laravel::url::to(&format!("/t/{}/billing/invoices/{}", tenant.slug, invoice.number)),
        },
    });

    match midtrans::open_payment_page(transaction).await {
        Ok(url) => {
            update!(invoice {
                redirect_url: Some(url.clone())
            })
            .await?;

            Ok(url)
        }
        Err(error) => {
            tracing::warn!(%error, invoice = invoice.number, "couldn't open a payment page");
            invalid!(billing => "Midtrans tidak bisa dihubungi atau menolak permintaan. Coba lagi sebentar.");
        }
    }
}

/// Asks Midtrans how an invoice stands and applies the answer. Every way of learning about a
/// payment comes through here, so nothing a browser or a notification says is taken on trust.
pub async fn sync(invoice: &Invoice) -> laravel::Result<()> {
    let answer = midtrans::status(&invoice.number).await.map_err(|error| {
        tracing::warn!(%error, invoice = invoice.number, "couldn't check a payment");
        laravel::abort(502)
    })?;

    let Some(answer) = answer else {
        if invoice.created_at < laravel::now().minus(INVOICE_HOURS.hours()).timestamp() {
            close(invoice, InvoiceStatus::Expired).await?;
        }

        return Ok(());
    };

    if !matches_invoice(invoice, &answer) {
        tracing::warn!(invoice = invoice.number, "a payment doesn't match its invoice");

        return Ok(());
    }

    let accepted = answer["fraud_status"].as_str().is_none_or(|fraud| fraud == "accept");
    match answer["transaction_status"].as_str().unwrap_or_default() {
        "settlement" | "capture" if accepted => settle(invoice, answer["payment_type"].as_str()).await,
        "expire" => close(invoice, InvoiceStatus::Expired).await,
        "deny" | "cancel" | "failure" => close(invoice, InvoiceStatus::Failed).await,
        "refund" | "partial_refund" | "chargeback" | "partial_chargeback" => reverse(invoice).await,
        _ => Ok(()),
    }
}

fn matches_invoice(invoice: &Invoice, answer: &Value) -> bool {
    let amount = answer["gross_amount"]
        .as_str()
        .and_then(|amount| amount.split('.').next())
        .and_then(|amount| amount.parse::<i64>().ok());
    let merchant = match (midtrans::merchant(), answer["merchant_id"].as_str()) {
        (Some(expected), Some(actual)) => expected == actual,
        _ => true,
    };

    amount == Some(invoice.amount) && merchant
}

/// Marks the invoice paid and adds its months, once however often we hear of the payment.
async fn settle(invoice: &Invoice, payment_type: Option<&str>) -> laravel::Result<()> {
    let tenant = Tenant::find_or_fail(invoice.tenant_id).await?;

    let applied = db::transaction(async |_| {
        lock(tenant.id).await?;
        let mut invoice = Invoice::find_or_fail(invoice.id).await?;
        if matches!(invoice.status, InvoiceStatus::Paid | InvoiceStatus::Refunded) {
            return Ok(false);
        }

        update!(invoice {
            status: InvoiceStatus::Paid,
            payment_type: payment_type.map(str::to_owned),
            paid_at: Some(laravel::now().timestamp()),
        })
        .await?;

        for line in lines_of(&invoice).await? {
            extend(tenant.id, &line.app_code, invoice.months).await?;
        }
        AuditEvent::record_system(&tenant, "invoice_paid", invoice.number.clone()).await?;

        Ok(true)
    })
    .await?;

    if let Some(code) = invoice.app_code.as_deref().filter(|_| applied) {
        tenants::activate(&tenant, code).await?;
    }

    Ok(())
}

/// Adds months after whatever is already paid, or from today if that has run out.
async fn extend(tenant_id: u64, code: &str, months: i64) -> laravel::Result<()> {
    let now: Timestamp = laravel::now().timestamp();
    let existing = subscription(tenant_id, code).await?;
    let from = existing.as_ref().map_or(now, |paid| paid.ends_at.max(now));
    let ends_at = from.plus(months.months());

    match existing {
        Some(mut paid) => {
            update!(paid { ends_at: ends_at }).await?;
        }
        None => {
            create!(Subscription {
                tenant_id: tenant_id,
                app_code: code,
                ends_at: ends_at,
            })
            .await?;
        }
    }

    Ok(())
}

async fn close(invoice: &Invoice, status: InvoiceStatus) -> laravel::Result<()> {
    update!(Invoice::query().filter(Invoice::id.eq(invoice.id) & Invoice::status.eq(InvoiceStatus::Pending)) {
        status: status
    })
    .await?;

    Ok(())
}

/// Money went back. Whether the paid time goes with it is the operator's call.
async fn reverse(invoice: &Invoice) -> laravel::Result<()> {
    let changed =
        update!(Invoice::query().filter(Invoice::id.eq(invoice.id) & Invoice::status.eq(InvoiceStatus::Paid)) {
            status: InvoiceStatus::Refunded
        })
        .await?;

    if changed > 0 {
        let tenant = Tenant::find_or_fail(invoice.tenant_id).await?;
        AuditEvent::record_system(&tenant, "payment_reversed", invoice.number.clone()).await?;
    }

    Ok(())
}

/// Whether some subscription needs paying soon or already.
pub async fn is_due(tenant_id: u64) -> laravel::Result<bool> {
    let prices = prices().await?;
    if prices.is_empty() {
        return Ok(false);
    }
    let soon = laravel::now().plus(GRACE_DAYS.days()).timestamp();

    Ok(Subscription::query()
        .filter(Subscription::tenant_id.eq(tenant_id) & Subscription::ends_at.le(soon))
        .get()
        .await?
        .iter()
        .any(|paid| price_of(&prices, &paid.app_code).is_some()))
}

pub async fn subscription(tenant_id: u64, code: &str) -> laravel::Result<Option<Subscription>> {
    Subscription::first_where(Subscription::tenant_id.eq(tenant_id) & Subscription::app_code.eq(code)).await
}

async fn lock(tenant_id: u64) -> laravel::Result<()> {
    db::table("tenants")
        .filter(col("id").eq(tenant_id))
        .lock_for_update()
        .value::<u64>("id")
        .await?;

    Ok(())
}

/// The application name as Midtrans accepts it in an order ID, short enough for the number column.
fn number_prefix() -> String {
    let slug = laravel::config().app.name.ascii().slug().to_uppercase();
    let prefix: String = slug.chars().take(30).collect();

    match prefix.trim_end_matches('-') {
        "" => "INV".to_owned(),
        prefix => prefix.to_owned(),
    }
}
