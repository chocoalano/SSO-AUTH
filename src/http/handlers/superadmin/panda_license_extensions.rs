use laravel::prelude::*;

use crate::actions::panda_licenses::{self, described};
use crate::models::{AuditEvent, PandaLicense, User};

#[laravel::input]
#[validate(authenticated)]
pub struct Extension {
    months: Option<i64>,
    /// Instead of months, to make up for time in which a paid license didn't work.
    days: Option<i64>,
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
    let (license, added) = match extension.days {
        Some(days) => (
            panda_licenses::compensate(panda_license, days).await?,
            format!("{days} hari"),
        ),
        None => {
            let months = extension.months.unwrap_or_default();
            (
                panda_licenses::extend(panda_license, months).await?,
                format!("{months} bulan"),
            )
        }
    };
    AuditEvent::record_admin(
        &admin,
        None,
        "admin_panda_license_extended",
        described(&license),
        &extension.reason,
    )
    .await?;

    Ok(Redirect::back().with("status", format!("Diperpanjang {added}.")))
}
