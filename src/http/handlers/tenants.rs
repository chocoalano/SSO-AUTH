use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::{Dates, ToSpan};
use serde_json::{Value, json};

use crate::actions::{billing, tenants};
use crate::http::handlers::{audit_events, billing as billing_page};
use crate::models::{
    AuditEvent, Branch, Company, Group, Invoice, InvoiceStatus, Membership, MembershipStatus, Role, Tenant,
    TenantPolicy, TenantStatus, User,
};
use crate::support::catalog::Catalog;
use crate::tenancy;

#[laravel::input]
#[validate(authenticated)]
pub struct NewTenant {
    #[validate(
        required.message(":Attribute wajib diisi."),
        max_length(120).message(":Attribute paling banyak :max karakter."),
        label = "nama"
    )]
    name: String,
    #[transform(lowercase)]
    #[validate(
        required.message(":Attribute wajib diisi."),
        min_length(3).message(":Attribute minimal :min karakter."),
        max_length(40).message(":Attribute paling banyak :max karakter."),
        regex(r"\A[a-z0-9]+(-[a-z0-9]+)*\z").message("Pakai huruf kecil, angka, dan tanda hubung di antaranya."),
        unique(Tenant::slug).message("Alamat ini sudah dipakai."),
        label = "alamat"
    )]
    slug: String,
}

#[laravel::auth::page(home)]
pub async fn index(Authenticated(user): Authenticated<User>) -> laravel::Result<Response> {
    let invitations: Vec<Value> = Membership::query()
        .with(Membership::tenant)
        .filter(Membership::email.eq(user.email.to_lowercase()) & Membership::status.eq(MembershipStatus::Invited))
        .order_by(Membership::id.asc())
        .get()
        .await?
        .into_iter()
        .map(|invitation| json!({ "id": invitation.id, "tenant": invitation.tenant.name, "role": invitation.role }))
        .collect();

    // Someone who is only an employee has nothing to do here.
    if invitations.is_empty() && is_only_an_employee(&user).await? {
        return Ok(Redirect::to("/account").into_response());
    }

    Ok(inertia::render(
        "console/Tenants",
        props! {
            console => shell(&user, None).await?,
            invitations => invitations,
            sizes => sizes(&user).await?,
        },
    )
    .into_response())
}

async fn is_only_an_employee(user: &User) -> laravel::Result<bool> {
    let roles: Vec<Role> = Membership::query()
        .filter(Membership::user_id.eq(user.id) & Membership::status.eq(MembershipStatus::Active))
        .get()
        .await?
        .into_iter()
        .map(|membership| membership.role)
        .collect();

    Ok(!roles.is_empty() && roles.iter().all(|role| !role.uses_console()))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Valid(new): Valid<NewTenant>,
) -> laravel::Result<Redirect> {
    let tenant = tenants::create(&user, &new.name, &new.slug).await?;
    AuditEvent::record_change(&user, &tenant, "tenant_created", &tenant.name).await?;

    Ok(Redirect::to(format!("/t/{}", tenant.slug)))
}

/// The overview: what the tenant can open, and what's left to set up.
pub async fn show(Authenticated(user): Authenticated<User>, tenant: Tenant) -> laravel::Result<Page> {
    let active = tenants::active_applications(&tenant).await?;
    let launcher = tenants::launcher(&tenant, &user).await?;
    let (companies, branches) = if tenant.status == TenantStatus::Active {
        tenancy::on_core(&tenant, count_companies).await?
    } else {
        (0, 0)
    };
    let memberships = Membership::query()
        .with(Membership::user)
        .filter(Membership::tenant_id.eq(tenant.id))
        .order_by(Membership::id.asc())
        .get()
        .await?;
    let (staff, employees): (Vec<_>, Vec<_>) = memberships.iter().partition(|other| other.role.uses_console());
    let counted = |status| staff.iter().filter(|other| other.status == status).count();
    let team: Vec<Value> = staff
        .iter()
        .take(5)
        .map(|other| {
            json!({
                "name": other.user.as_ref().map(|member| member.name.clone()),
                "email": other.email,
                "role": other.role,
                "status": other.status,
            })
        })
        .collect();

    let catalog = Catalog::load().await?;
    // Offered, or already in use here.
    let available: Vec<_> = catalog
        .all()
        .iter()
        .filter(|app| !app.is_retired() || active.iter().any(|other| other.code == app.code))
        .collect();
    let coverage: Vec<Value> = [Group::Fondasi, Group::Operasional, Group::Penjualan]
        .into_iter()
        .map(|group| {
            json!({
                "group": group,
                "active": active.iter().filter(|app| app.category == group).count(),
                "total": available.iter().filter(|app| app.category == group).count(),
            })
        })
        .collect();

    // The audit trail and the money are for managers, here as on their own pages.
    let (activity, trend, unpaid_invoices, expiring) = if user.can(TenantPolicy::manage, &tenant).await? {
        let unpaid = Invoice::tenant_id.eq(tenant.id) & Invoice::status.eq(InvoiceStatus::Pending);
        let mut expiring = billing_page::subscriptions(&tenant).await?;
        expiring.retain(|subscription| subscription["state"] != "paid");

        (
            Some(audit_events::recent(&tenant, 6).await?),
            Some(trend(&tenant).await?),
            Some(Invoice::query().filter(unpaid).count().await?),
            Some(expiring),
        )
    } else {
        (None, None, None, None)
    };

    Ok(inertia::render(
        "console/Overview",
        props! {
            console => shell(&user, Some(&tenant)).await?,
            details => json!({ "publicId": tenant.public_id, "createdAt": tenant.created_at }),
            launcher => launcher,
            activeApps => active.len(),
            catalog => available.len(),
            companies => companies,
            branches => branches,
            members => counted(MembershipStatus::Active),
            invited => counted(MembershipStatus::Invited),
            employees => employees.len(),
            team => team,
            coverage => coverage,
            activity => activity,
            trend => trend,
            unpaidInvoices => unpaid_invoices,
            expiring => expiring,
        },
    ))
}

/// When the changes of the last three months happened; the page buckets them into days.
async fn trend(tenant: &Tenant) -> laravel::Result<Value> {
    let now = laravel::now();
    let since = now.minus(90.days()).timestamp();
    let at: Vec<_> = AuditEvent::query()
        .filter(AuditEvent::tenant_id.eq(tenant.id) & AuditEvent::created_at.ge(since))
        .get()
        .await?
        .into_iter()
        .map(|event| event.created_at)
        .collect();

    Ok(json!({ "until": now.timestamp(), "at": at }))
}

/// Archived companies and their branches are left out.
async fn count_companies() -> laravel::Result<(u64, u64)> {
    let open: Vec<u64> = Company::query()
        .filter(Company::archived_at.is_null())
        .get()
        .await?
        .into_iter()
        .map(|company| company.id)
        .collect();
    let companies = open.len() as u64;
    let branches = Branch::query().filter(Branch::company_id.is_in(open)).count().await?;

    Ok((companies, branches))
}

/// For each of the user's tenants, how many people and applications it has.
async fn sizes(user: &User) -> laravel::Result<Value> {
    let mine = Membership::query()
        .with(Membership::tenant)
        .filter(Membership::user_id.eq(user.id) & Membership::status.eq(MembershipStatus::Active))
        .get()
        .await?;
    let mut sizes = serde_json::Map::new();

    for membership in mine.iter().filter(|membership| membership.role.uses_console()) {
        let tenant = &membership.tenant;
        let active = Membership::tenant_id.eq(tenant.id)
            & Membership::status.eq(MembershipStatus::Active)
            & Membership::role.ne(Role::Employee);

        sizes.insert(
            tenant.slug.clone(),
            json!({
                "members": Membership::query().filter(active).count().await?,
                "applications": tenants::active_applications(tenant).await?.len(),
            }),
        );
    }

    Ok(Value::Object(sizes))
}

/// What the console frame shows on every page: who is signed in and which tenants they can switch to.
pub async fn shell(user: &User, current: Option<&Tenant>) -> laravel::Result<Value> {
    let mut memberships = Membership::query()
        .with(Membership::tenant)
        .filter(Membership::user_id.eq(user.id) & Membership::status.eq(MembershipStatus::Active))
        .order_by(Membership::id.asc())
        .get()
        .await?;
    // The switcher lists the consoles this person can open.
    memberships.retain(|membership| membership.role.uses_console());
    let role: Option<Role> = current.and_then(|current| {
        memberships
            .iter()
            .find(|membership| membership.tenant_id == current.id)
            .map(|membership| membership.role)
    });
    let tenants: Vec<Value> = memberships
        .iter()
        .map(|membership| {
            json!({
                "name": membership.tenant.name,
                "slug": membership.tenant.slug,
                "role": membership.role,
                "status": membership.tenant.status,
            })
        })
        .collect();

    // Keeps the policy's answer, not the role name, in charge of what the page offers.
    let can_manage = match current {
        Some(tenant) => user.can(TenantPolicy::manage, tenant).await?,
        None => false,
    };

    let billing_due = match current {
        Some(tenant) if can_manage => billing::is_due(tenant.id).await?,
        _ => false,
    };

    Ok(json!({
        "billingDue": billing_due,
        "user": { "name": user.name, "email": user.email },
        "tenant": current.map(|tenant| json!({
            "name": tenant.name,
            "slug": tenant.slug,
            "role": role,
            "status": tenant.status,
            "step": tenant.provisioning_step,
            "error": tenant.provisioning_error,
        })),
        "tenants": tenants,
        "canManage": can_manage,
        "superadmin": user.is_superadmin(),
    }))
}
