use laravel::db::col;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::http::handlers::superadmin::{event_rows, shell, support_operation_approvals, support_operations, tally};
use crate::models::{
    AppPrice, AuditEvent, Invoice, Membership, MembershipStatus, Subscription, Tenant, TenantApplication, TenantStatus,
    User,
};
use crate::support::catalog::Catalog;

#[laravel::query]
pub struct Listing {
    q: Option<String>,
    status: Option<String>,
}

pub async fn index(
    Authenticated(admin): Authenticated<User>,
    session: Session,
    Query(listing): Query<Listing>,
) -> laravel::Result<Page> {
    let term = listing.q.as_deref().filter(|term| !term.is_empty());
    let mut query = Tenant::query().filter(term.map(|term| Tenant::name.contains(term) | Tenant::slug.contains(term)));
    if let Some(status) = listing.status.as_deref().filter(|status| !status.is_empty()) {
        query = query.filter(col("status").eq(status));
    }
    let page = query
        .order_by(Tenant::id.desc())
        .paginate(15)
        .await?
        .with_query_string();
    let ids: Vec<u64> = page.items().iter().map(|tenant| tenant.id).collect();

    let members: Vec<u64> = Membership::query()
        .filter(Membership::tenant_id.is_in(ids.clone()) & Membership::status.eq(MembershipStatus::Active))
        .pluck(Membership::tenant_id)
        .await?;
    let applications: Vec<u64> = TenantApplication::query()
        .filter(TenantApplication::tenant_id.is_in(ids) & TenantApplication::disabled_at.is_null())
        .pluck(TenantApplication::tenant_id)
        .await?;
    let (members, applications) = (tally(members), tally(applications));
    let tenants = page.map(|tenant| {
        json!({
            "name": tenant.name,
            "slug": tenant.slug,
            "status": tenant.status,
            "error": tenant.provisioning_error,
            "members": members.get(&tenant.id).copied().unwrap_or_default(),
            "applications": applications.get(&tenant.id).copied().unwrap_or_default(),
            "createdAt": tenant.created_at,
        })
    });

    let statuses: Vec<TenantStatus> = Tenant::query().pluck(Tenant::status).await?;
    let counted = |wanted| statuses.iter().filter(|status| **status == wanted).count();
    let counts = json!({
        "all": statuses.len(),
        "active": counted(TenantStatus::Active),
        "provisioning": counted(TenantStatus::Provisioning) + counted(TenantStatus::Requested),
        "failed": counted(TenantStatus::Failed),
        "suspended": counted(TenantStatus::Suspended),
    });

    Ok(inertia::render(
        "superadmin/Tenants",
        props! {
            admin => shell(&admin, &session),
            tenants => tenants,
            counts => counts,
            filters => json!({ "q": listing.q, "status": listing.status }),
        },
    ))
}

/// What the platform knows about a tenant. Its own database is not read: that is its business.
pub async fn show(
    Authenticated(admin): Authenticated<User>,
    session: Session,
    tenant: Tenant,
) -> laravel::Result<Page> {
    let members: Vec<Value> = Membership::query()
        .with(Membership::user)
        .filter(Membership::tenant_id.eq(tenant.id))
        .order_by(Membership::id.asc())
        .get()
        .await?
        .into_iter()
        .map(|membership| {
            json!({
                "id": membership.id,
                "userId": membership.user_id,
                "name": membership.user.as_ref().map(|member| member.name.clone()),
                "email": membership.email,
                "role": membership.role,
                "status": membership.status,
            })
        })
        .collect();

    let catalog = Catalog::load().await?;
    let rows = TenantApplication::query()
        .filter(TenantApplication::tenant_id.eq(tenant.id))
        .get()
        .await?;
    let paid = Subscription::query()
        .filter(Subscription::tenant_id.eq(tenant.id))
        .get()
        .await?;
    let prices = AppPrice::query().get().await?;
    let applications: Vec<Value> = catalog
        .all()
        .iter()
        .filter_map(|app| {
            let row = rows.iter().find(|row| row.app_code == app.code)?;

            Some(json!({
                "code": app.code,
                "area": app.area,
                "status": row.status,
                "error": row.error,
                "disabledAt": row.disabled_at,
                "price": prices.iter().find(|price| price.app_code == app.code).map(|price| price.monthly_amount),
                "paidUntil": paid.iter().find(|paid| paid.app_code == app.code).map(|paid| paid.ends_at),
            }))
        })
        .collect();

    let invoices: Vec<Value> = Invoice::query()
        .filter(Invoice::tenant_id.eq(tenant.id))
        .order_by(Invoice::id.desc())
        .limit(10)
        .get()
        .await?
        .into_iter()
        .map(|invoice| {
            json!({
                "number": invoice.number,
                "status": invoice.status,
                "amount": invoice.amount,
                "createdAt": invoice.created_at,
                "paidAt": invoice.paid_at,
            })
        })
        .collect();
    let history = AuditEvent::query()
        .filter(AuditEvent::tenant_id.eq(tenant.id))
        .order_by(AuditEvent::id.desc())
        .limit(20)
        .get()
        .await?;

    let (operations, operation_runs) = support_operations::props(&admin, &tenant).await?;
    let operation_approvals = support_operation_approvals::props(&admin, &tenant).await?;

    Ok(inertia::render(
        "superadmin/Tenant",
        props! {
            admin => shell(&admin, &session),
            tenant => json!({
                "name": tenant.name,
                "slug": tenant.slug,
                "publicId": tenant.public_id,
                "status": tenant.status,
                "step": tenant.provisioning_step,
                "error": tenant.provisioning_error,
                "database": tenant.database_name,
                "createdAt": tenant.created_at,
            }),
            members => members,
            applications => applications,
            invoices => invoices,
            history => event_rows(&history).await?,
            support => admin.is_support(),
            operations => operations,
            operationRuns => operation_runs,
            operationApprovals => operation_approvals,
        },
    ))
}
