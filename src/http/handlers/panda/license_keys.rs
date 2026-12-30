use laravel::auth::Auth;
use laravel::hash::Password;
use laravel::prelude::*;
use laravel::validation::invalid;

use super::{page_of, reveal};
use crate::actions::{accounts, panda_licenses};
use crate::models::{AuditEvent, PandaLicense, PandaLicensePolicy, User};

#[laravel::input]
#[validate(authorize(PandaLicensePolicy::manage, route("panda_license")))]
pub struct Confirmation {
    #[validate(required.message(":Attribute wajib diisi."), label = "password sekarang")]
    pub current_password: Password,
}

/// Replaces the license's key.
pub async fn store(
    auth: Auth<User>,
    Authenticated(user): Authenticated<User>,
    panda_license: PandaLicense,
    Valid(form): Valid<Confirmation>,
) -> laravel::Result<Redirect> {
    accounts::confirm_password(&auth, &user, &form.current_password).await?;
    if panda_license.revoked_at.is_some() {
        invalid!(current_password => "Lisensi ini sudah dicabut.");
    }

    let key = panda_licenses::replace_key(panda_license.clone()).await?;
    AuditEvent::record_own(
        Some(user.id),
        "panda_license_key_replaced",
        panda_licenses::described(&panda_license),
    )
    .await?;
    accounts::notify(
        &user,
        "Key Panda Panel diganti",
        &format!("Key lama lisensi #{} tidak berlaku lagi.", panda_license.id),
    )
    .await?;

    reveal(page_of(&panda_license), &key, "Key diganti.")
}
