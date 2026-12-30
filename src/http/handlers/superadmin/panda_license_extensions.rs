use laravel::prelude::*;

use crate::actions::panda_licenses;
use crate::http::handlers::superadmin::panda_licenses::described;
use crate::models::{AuditEvent, PandaLicense, User};

#[laravel::input]
#[validate(authenticated)]
pub struct Extension {
    months: i64,
    #[validate(
        required.message("Tulis alasannya."),
        min_length(5).message("Alasan paling sedikit :min karakter."),
        max_length(255).message("Alasan paling banyak :max karakter.")
    )]
    reason: String,
}

pub async fn store(
    Authenticated(admin): Authenticated<User>,
    panda_license: PandaLicense,
    Valid(extension): Valid<Extension>,
) -> laravel::Result<Redirect> {
    let license = panda_licenses::extend(panda_license, extension.months).await?;
    AuditEvent::record_admin(
        &admin,
        None,
        "admin_panda_license_extended",
        described(&license),
        &extension.reason,
    )
    .await?;

    Ok(Redirect::back().with("status", format!("Diperpanjang {} bulan.", extension.months)))
}
