use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::invalid;
use serde_json::{Value, json};

use crate::actions::{access, tenants};
use crate::http::handlers::tenants::shell;
use crate::models::{AuditEvent, Membership, Role, Tenant, TenantPolicy, User};

#[laravel::input]
#[validate(authenticated)]
pub struct NewMember {
    #[transform(lowercase)]
    #[validate(
        required.message(":Attribute wajib diisi."),
        email.message("Masukkan alamat email yang valid."),
        max_length(255).message(":Attribute paling banyak :max karakter."),
        label = "email"
    )]
    email: String,
    role: Role,
}

#[laravel::input]
#[validate(authenticated)]
pub struct RoleChange {
    role: Role,
}

pub async fn index(Authenticated(user): Authenticated<User>, tenant: Tenant) -> laravel::Result<Page> {
    let memberships = Membership::query()
        .with(Membership::user)
        .filter(Membership::tenant_id.eq(tenant.id))
        .order_by(Membership::id.asc())
        .get()
        .await?;
    let applications: Vec<String> = tenants::requested_applications(&tenant)
        .await?
        .into_iter()
        .map(|(app, _)| app.code)
        .collect();
    let mut held = access::of_members(tenant.id, memberships.iter().filter_map(|m| m.user_id).collect()).await?;
    let (staff, employees): (Vec<_>, Vec<_>) = memberships
        .into_iter()
        .partition(|membership| membership.role.uses_console());
    let mut listed = |memberships: Vec<Membership>| -> Vec<Value> {
        memberships
            .into_iter()
            .map(|membership| {
                let mut access = membership.user_id.and_then(|id| held.remove(&id)).unwrap_or_default();
                // A disabled application keeps its roles for when it returns.
                access.retain(|code, _| applications.contains(code));

                json!({
                    "id": membership.id,
                    "name": membership.user.as_ref().map(|member| member.name.clone()),
                    "email": membership.email,
                    "role": membership.role,
                    "status": membership.status,
                    "since": membership.created_at,
                    "isYou": membership.user_id == Some(user.id),
                    "access": access,
                })
            })
            .collect()
    };
    let members = listed(staff);
    // Their addresses may be personal ones, so only who manages the tenant sees them.
    let employees = if user.can(TenantPolicy::manage, &tenant).await? {
        Some(listed(employees))
    } else {
        None
    };

    Ok(inertia::render(
        "console/Members",
        props! {
            console => shell(&user, Some(&tenant)).await?,
            members => members,
            employees => employees,
            applications => applications,
        },
    ))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    tenant: Tenant,
    Valid(new): Valid<NewMember>,
) -> laravel::Result<Redirect> {
    user.authorize(TenantPolicy::manage, &tenant).await?;

    if new.role == Role::Owner {
        user.authorize(TenantPolicy::manage_owners, &tenant).await?;
    }

    refuse_employee_role(new.role)?;

    let membership = tenants::invite(&tenant, &new.email, new.role).await?;
    AuditEvent::record_change(&user, &tenant, "member_invited", &membership.email).await?;

    Ok(Redirect::back().with("status", "Undangan dikirim."))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    tenant: Tenant,
    membership: Membership,
    Valid(change): Valid<RoleChange>,
) -> laravel::Result<Redirect> {
    authorize_change(&user, &tenant, &membership).await?;

    if change.role == Role::Owner {
        user.authorize(TenantPolicy::manage_owners, &tenant).await?;
    }

    if membership.role != change.role {
        refuse_employee_role(change.role)?;
    }

    let email = membership.email.clone();
    tenants::change_role(&tenant, membership, change.role).await?;
    AuditEvent::record_change(&user, &tenant, "member_role_changed", email).await?;

    Ok(Redirect::back().with("status", "Peran diperbarui."))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    tenant: Tenant,
    membership: Membership,
) -> laravel::Result<Redirect> {
    authorize_change(&user, &tenant, &membership).await?;

    let email = membership.email.clone();
    tenants::remove(&tenant, membership).await?;
    AuditEvent::record_change(&user, &tenant, "member_removed", email).await?;

    // Someone who removed themselves can no longer see the page they came from.
    if tenant.role_of(&user).await?.is_none() {
        return Ok(Redirect::to("/tenants").with("status", format!("Anda keluar dari {}.", tenant.name)));
    }

    Ok(Redirect::back().with("status", "Anggota dicabut."))
}

/// Only an application makes an employee: the console neither invites one nor demotes anyone to it.
fn refuse_employee_role(role: Role) -> laravel::Result<()> {
    if role == Role::Employee {
        invalid!(role => "Karyawan diundang dari aplikasinya, bukan dari console.");
    }

    Ok(())
}

/// Admins manage members, but only owners change an owner.
pub async fn authorize_change(user: &User, tenant: &Tenant, membership: &Membership) -> laravel::Result<()> {
    user.authorize(TenantPolicy::manage, tenant).await?;

    if membership.role == Role::Owner {
        user.authorize(TenantPolicy::manage_owners, tenant).await?;
    }

    Ok(())
}
