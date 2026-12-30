use laravel::auth::Auth;
use laravel::prelude::*;

use super::license_keys::Confirmation;
use super::{page_of, reveal};
use crate::actions::{accounts, panda_licenses};
use crate::models::{AuditEvent, PandaLicense, User};

/// Shows a key that is in use. The password is asked for every time: an unlocked screen is not enough.
pub async fn store(
    auth: Auth<User>,
    Authenticated(user): Authenticated<User>,
    panda_license: PandaLicense,
    Valid(form): Valid<Confirmation>,
) -> laravel::Result<Redirect> {
    accounts::confirm_password(&auth, &user, &form.current_password).await?;

    AuditEvent::record_own(
        Some(user.id),
        "panda_license_key_revealed",
        panda_licenses::described(&panda_license),
    )
    .await?;
    accounts::notify(
        &user,
        "Key Panda Panel ditampilkan",
        &format!(
            "Key lengkap lisensi #{} baru saja ditampilkan di akun Anda.",
            panda_license.id
        ),
    )
    .await?;

    reveal(page_of(&panda_license), &panda_license.key, "Key ditampilkan.")
}
