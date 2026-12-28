use laravel::db::{self, col};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::{Dates, ToSpan};
use serde::Serialize;
use serde_json::json;

use crate::actions::billing;
use crate::http::handlers::superadmin::shell;
use crate::models::{Invoice, InvoiceStatus, Subscription, Tenant, User};

#[laravel::query]
pub struct Listing {
    q: Option<String>,
    status: Option<String>,
}

#[derive(db::FromRow, Serialize)]
pub struct MonthTotal {
    pub month: String,
    pub amount: i64,
}

/// Paid invoices added up per month in Jakarta, oldest first, for the last year.
pub async fn revenue_per_month() -> laravel::Result<Vec<MonthTotal>> {
    db::table("invoices")
        .select((
            db::raw!("to_char(paid_at + interval '7 hours', 'YYYY-MM')").alias("month"),
            db::raw!("coalesce(sum(amount), 0)::bigint").alias("amount"),
        ))
        .filter(col("status").eq("paid") & col("paid_at").ge((laravel::now().minus(366_i64.days())).timestamp()))
        .group_by([db::raw!("to_char(paid_at + interval '7 hours', 'YYYY-MM')")])
        .order_by(db::raw!("1"))
        .get::<MonthTotal>()
        .await
}

#[derive(db::FromRow, Serialize)]
pub struct AppMonthTotal {
    pub month: String,
    pub app: String,
    pub amount: i64,
}

/// The same year of paid invoices, split by the application each line charged for. Newest first.
async fn revenue_per_app() -> laravel::Result<Vec<AppMonthTotal>> {
    db::table("invoice_lines as line")
        .join("invoices as invoice", col("invoice.id").eq(col("line.invoice_id")))
        .select((
            db::raw!("to_char(invoice.paid_at + interval '7 hours', 'YYYY-MM')").alias("month"),
            col("line.app_code").alias("app"),
            db::raw!("coalesce(sum(line.monthly_amount * invoice.months), 0)::bigint").alias("amount"),
        ))
        .filter(
            col("invoice.status").eq("paid")
                & col("invoice.paid_at").ge((laravel::now().minus(366_i64.days())).timestamp()),
        )
        .group_by([
            db::raw!("to_char(invoice.paid_at + interval '7 hours', 'YYYY-MM')"),
            db::raw!("line.app_code"),
        ])
        .order_by(col("month").desc())
        .order_by(col("app"))
        .get::<AppMonthTotal>()
        .await
}

pub async fn index(
    Authenticated(admin): Authenticated<User>,
    session: Session,
    Query(listing): Query<Listing>,
) -> laravel::Result<Page> {
    let mut query = Invoice::query().filter(
        listing
            .q
            .as_deref()
            .filter(|term| !term.is_empty())
            .map(|term| Invoice::number.contains(term)),
    );
    if let Some(status) = listing.status.as_deref().filter(|status| !status.is_empty()) {
        query = query.filter(col("status").eq(status));
    }
    let page = query
        .order_by(Invoice::id.desc())
        .paginate(15)
        .await?
        .with_query_string();
    let tenants = Tenant::query()
        .filter(Tenant::id.is_in(page.items().iter().map(|invoice| invoice.tenant_id).collect::<Vec<_>>()))
        .get()
        .await?;
    let invoices = page.map(|invoice| {
        let tenant = tenants.iter().find(|tenant| tenant.id == invoice.tenant_id);

        json!({
            "number": invoice.number,
            "tenant": tenant.map(|tenant| json!({ "name": tenant.name, "slug": tenant.slug })),
            "status": invoice.status,
            "amount": invoice.amount,
            "months": invoice.months,
            "paymentType": invoice.payment_type,
            "createdAt": invoice.created_at,
            "paidAt": invoice.paid_at,
        })
    });

    let waiting: Vec<i64> = Invoice::query()
        .filter(Invoice::status.eq(InvoiceStatus::Pending))
        .pluck(Invoice::amount)
        .await?;
    let paid = Invoice::query()
        .filter(Invoice::status.eq(InvoiceStatus::Paid))
        .count()
        .await?;
    let subscriptions = Subscription::query()
        .filter(Subscription::ends_at.gt(laravel::now()))
        .count()
        .await?;

    Ok(inertia::render(
        "superadmin/Billing",
        props! {
            admin => shell(&admin, &session),
            paymentsEnabled => billing::enforced(),
            canPay => billing::can_pay(),
            invoices => invoices,
            revenue => revenue_per_month().await?,
            revenueByApp => revenue_per_app().await?,
            stats => json!({
                "paid": paid,
                "pending": waiting.len(),
                "pendingAmount": waiting.iter().sum::<i64>(),
                "subscriptions": subscriptions,
            }),
            filters => json!({ "q": listing.q, "status": listing.status }),
        },
    ))
}
