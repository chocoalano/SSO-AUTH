use laravel::prelude::*;

use crate::actions::tenants;
use crate::models::{AuditEvent, Tenant, TenantPolicy, User};

/// Another attempt at preparing whatever failed.
pub async fn store(Authenticated(user): Authenticated<User>, tenant: Tenant) -> laravel::Result<Redirect> {
    user.authorize(TenantPolicy::manage, &tenant).await?;

    tenants::retry_provisioning(&tenant).await?;
    AuditEvent::record_change(&user, &tenant, "provisioning_requested", &tenant.name).await?;

    Ok(Redirect::back().with("status", "Penyiapan dijalankan ulang."))
}
