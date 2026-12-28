use laravel::prelude::*;

use crate::actions::tenants;
use crate::models::{AuditEvent, Membership, Tenant, User};

pub async fn update(Authenticated(user): Authenticated<User>, membership: Membership) -> laravel::Result<Redirect> {
    let membership = tenants::accept(membership, &user).await?;
    let tenant = Tenant::find_or_fail(membership.tenant_id).await?;
    AuditEvent::record_change(&user, &tenant, "invitation_accepted", &membership.email).await?;

    if !membership.role.uses_console() {
        return Ok(Redirect::to("/account").with("status", format!("Anda bergabung dengan {}.", tenant.name)));
    }

    Ok(Redirect::to(format!("/t/{}", tenant.slug)))
}
