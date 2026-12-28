use laravel::prelude::*;
use laravel::validation::invalid;

use crate::actions::tenants;
use crate::http::handlers::superadmin::Justification;
use crate::models::{AuditEvent, Tenant, TenantStatus, User};

pub async fn store(
    Authenticated(admin): Authenticated<User>,
    tenant: Tenant,
    Valid(why): Valid<Justification>,
) -> laravel::Result<Redirect> {
    if tenant.status == TenantStatus::Suspended {
        invalid!(tenant => "Aktifkan tenant ini dulu.");
    }

    tenants::retry_provisioning(&tenant).await?;
    AuditEvent::record_admin(
        &admin,
        Some(&tenant),
        "admin_provisioning_retried",
        &tenant.name,
        &why.reason,
    )
    .await?;

    Ok(Redirect::back().with("status", "Penyiapan dijalankan ulang."))
}
