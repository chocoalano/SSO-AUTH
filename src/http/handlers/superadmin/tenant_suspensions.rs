use laravel::prelude::*;
use laravel::validation::invalid;

use crate::actions::tenants;
use crate::http::handlers::superadmin::Justification;
use crate::models::{AuditEvent, Tenant, TenantStatus, User};

pub async fn store(
    Authenticated(admin): Authenticated<User>,
    mut tenant: Tenant,
    Valid(why): Valid<Justification>,
) -> laravel::Result<Redirect> {
    if tenant.status == TenantStatus::Suspended {
        invalid!(tenant => "Tenant ini sudah ditangguhkan.");
    }

    tenants::close(&mut tenant).await?;
    // Closes the database logins on the worker that holds the provisioner's credentials.
    tenants::provision(&tenant).await?;
    AuditEvent::record_admin(
        &admin,
        Some(&tenant),
        "admin_tenant_suspended",
        &tenant.name,
        &why.reason,
    )
    .await?;

    Ok(Redirect::back().with("status", format!("{} ditangguhkan.", tenant.name)))
}

pub async fn destroy(
    Authenticated(admin): Authenticated<User>,
    mut tenant: Tenant,
    Valid(why): Valid<Justification>,
) -> laravel::Result<Redirect> {
    if tenant.status != TenantStatus::Suspended {
        invalid!(tenant => "Tenant ini tidak sedang ditangguhkan.");
    }

    tenants::reopen(&mut tenant).await?;
    tenants::provision(&tenant).await?;
    AuditEvent::record_admin(&admin, Some(&tenant), "admin_tenant_resumed", &tenant.name, &why.reason).await?;

    Ok(Redirect::back().with("status", format!("{} diaktifkan lagi.", tenant.name)))
}
