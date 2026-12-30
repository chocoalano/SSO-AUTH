use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};

use crate::actions::panda_licenses::described;
use crate::actions::two_factor;
use crate::http::handlers::superadmin::panda_licenses::reveal;
use crate::http::middleware::CODE_NEEDED;
use crate::models::{AuditEvent, PandaLicense, User};

#[laravel::input]
#[validate(authenticated)]
pub struct KeyRequest {
    code: Option<String>,
    #[validate(
        required.message("Tulis alasannya."),
        min_length(5).message("Alasan paling sedikit :min karakter."),
        max_length(255).message("Alasan paling banyak :max karakter.")
    )]
    reason: String,
}

/// Shows a key that is in use. Unlike a change, this asks for a new code every time: within the
/// quarter hour a code is trusted for, a stolen session could otherwise read every key.
pub async fn store(
    Authenticated(admin): Authenticated<User>,
    panda_license: PandaLicense,
    form: ValidRequest<KeyRequest>,
) -> laravel::Result<Redirect> {
    let ip = form.request().ip().to_string();
    let is_proven = match &form.code {
        Some(code) => two_factor::check(&admin, code, Some(ip)).await?.is_some(),
        None => false,
    };
    if !is_proven {
        invalid!(code => CODE_NEEDED);
    }

    AuditEvent::record_admin(
        &admin,
        None,
        "admin_panda_license_key_revealed",
        described(&panda_license),
        &form.reason,
    )
    .await?;

    reveal(&panda_license, &panda_license.key, "Key ditampilkan.")
}
