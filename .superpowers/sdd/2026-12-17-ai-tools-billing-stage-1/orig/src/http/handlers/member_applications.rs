use laravel::prelude::*;
use laravel::validation::invalid;

use crate::actions::{access, applications, tenants};
use crate::http::handlers::members::authorize_change;
use crate::http::handlers::tenant_applications::find;
use crate::models::{AuditEvent, Membership, Tenant, User};

#[laravel::input]
#[validate(authenticated)]
pub struct AccessChange {
    level: access::Level,
}

#[derive(serde::Deserialize)]
pub struct AppParam {
    app: String,
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    tenant: Tenant,
    membership: Membership,
    Params(params): Params<AppParam>,
    Valid(change): Valid<AccessChange>,
) -> laravel::Result<Redirect> {
    authorize_change(&user, &tenant, &membership).await?;
    let app = find(&params.app).await?;

    let Some(member) = membership.user_id else {
        invalid!(member => "Akses diatur setelah undangan diterima.");
    };

    let requested = tenants::requested_applications(&tenant).await?;
    if !requested.iter().any(|(other, _)| other.code == app.code) {
        invalid!(application => format!("Aktifkan {} dulu untuk tenant ini.", app.code));
    }

    access::set(tenant.id, member, &app.code, change.level).await?;
    applications::access_changed(&tenant, vec![member], Some(&app.code)).await?;

    let label = match change.level {
        access::Level::None => "tanpa akses",
        access::Level::User => "pengguna",
        access::Level::Admin => "admin aplikasi",
    };
    AuditEvent::record_change(
        &user,
        &tenant,
        "app_access_changed",
        format!("{} · {}: {label}", membership.email, app.code),
    )
    .await?;

    Ok(Redirect::back().with("status", format!("Akses {} diperbarui.", app.code)))
}
