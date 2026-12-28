use laravel::model::update;
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::http::handlers::tenant_applications::{AppParam, find};
use crate::models::{AuditEvent, Tenant, TenantApplication, TenantPolicy, User};

#[laravel::input]
#[validate(authenticated)]
pub struct Switch {
    enabled: bool,
}

/// Whether an application may give and take away access on the tenant's behalf.
pub async fn update(
    Authenticated(user): Authenticated<User>,
    tenant: Tenant,
    Params(params): Params<AppParam>,
    Valid(switch): Valid<Switch>,
) -> laravel::Result<Redirect> {
    user.authorize(TenantPolicy::manage, &tenant).await?;
    let app = find(&params.app).await?;

    let changed = update!(TenantApplication::query().filter(
        TenantApplication::tenant_id.eq(tenant.id)
            & TenantApplication::app_code.eq(&app.code)
            & TenantApplication::disabled_at.is_null()
    ) {
        manages_access: switch.enabled
    })
    .await?;
    if changed == 0 {
        invalid!(application => format!("Aktifkan {} dulu untuk tenant ini.", app.code));
    }

    let (action, status) = if switch.enabled {
        (
            "app_access_management_enabled",
            format!("{} boleh mengelola akses karyawan.", app.code),
        )
    } else {
        (
            "app_access_management_disabled",
            format!("{} tidak lagi mengelola akses karyawan.", app.code),
        )
    };
    AuditEvent::record_change(&user, &tenant, action, &app.code).await?;

    Ok(Redirect::back().with("status", status))
}
