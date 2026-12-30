use laravel::prelude::*;

use crate::actions::panda_licenses::{self, described};
use crate::http::handlers::superadmin::Justification;
use crate::http::handlers::superadmin::panda_licenses::reveal;
use crate::models::{AuditEvent, PandaLicense, User};

/// Replaces the license's key.
pub async fn store(
    Authenticated(admin): Authenticated<User>,
    panda_license: PandaLicense,
    Valid(why): Valid<Justification>,
) -> laravel::Result<Redirect> {
    let key = panda_licenses::replace_key(panda_license.clone()).await?;
    AuditEvent::record_admin(
        &admin,
        None,
        "admin_panda_license_key_replaced",
        described(&panda_license),
        &why.reason,
    )
    .await?;

    reveal(&panda_license, &key, "Key diganti.")
}
