use laravel::prelude::*;
use laravel::validation::invalid;

use super::domain_from;
use crate::actions::{accounts, panda_licenses};
use crate::models::{AuditEvent, PandaLicense, PandaLicensePolicy, User};

#[laravel::input]
#[validate(authorize(PandaLicensePolicy::manage, route("panda_license")))]
pub struct NewDomain {
    domain: Option<String>,
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    panda_license: PandaLicense,
    Valid(form): Valid<NewDomain>,
) -> laravel::Result<Redirect> {
    let Some(domain) = domain_from(form.domain.as_deref())? else {
        invalid!(domain => "Tulis domain production-nya.");
    };
    if panda_license.domain.as_ref() == Some(&domain) {
        return Ok(Redirect::back());
    }

    let license = panda_licenses::move_to(&panda_license, domain.clone()).await?;
    AuditEvent::record_own(
        Some(user.id),
        "panda_license_moved",
        panda_licenses::described(&license),
    )
    .await?;
    accounts::notify(
        &user,
        "Domain lisensi Panda Panel diganti",
        &format!(
            "Lisensi #{} sekarang untuk {domain}. Key yang sama ditolak di domain lain.",
            license.id
        ),
    )
    .await?;

    Ok(Redirect::back().with("status", "Domain disimpan."))
}
