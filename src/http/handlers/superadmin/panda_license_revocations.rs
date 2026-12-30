use laravel::prelude::*;

use crate::actions::panda_licenses;
use crate::http::handlers::superadmin::Justification;
use crate::http::handlers::superadmin::panda_licenses::described;
use crate::models::{AuditEvent, PandaLicense, User};

pub async fn store(
    Authenticated(admin): Authenticated<User>,
    panda_license: PandaLicense,
    Valid(why): Valid<Justification>,
) -> laravel::Result<Redirect> {
    let target = described(&panda_license);
    panda_licenses::revoke(panda_license).await?;
    AuditEvent::record_admin(&admin, None, "admin_panda_license_revoked", target, &why.reason).await?;

    Ok(Redirect::back().with("status", "Key dicabut."))
}

pub async fn destroy(
    Authenticated(admin): Authenticated<User>,
    panda_license: PandaLicense,
    Valid(why): Valid<Justification>,
) -> laravel::Result<Redirect> {
    let target = described(&panda_license);
    panda_licenses::restore(panda_license).await?;
    AuditEvent::record_admin(&admin, None, "admin_panda_license_restored", target, &why.reason).await?;

    Ok(Redirect::back().with("status", "Key dipulihkan."))
}
