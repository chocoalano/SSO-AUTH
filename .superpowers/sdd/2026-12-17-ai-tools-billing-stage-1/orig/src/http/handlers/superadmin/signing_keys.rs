use laravel::prelude::*;

use crate::actions::oidc;
use crate::models::{AuditEvent, User};

#[laravel::input]
#[validate(authenticated)]
pub struct Rotation {
    /// The old key leaked, so it stops being published at once.
    revoke_old: Option<bool>,
    #[validate(
        required.message("Tulis alasannya."),
        min_length(5).message("Alasan paling sedikit :min karakter."),
        max_length(255).message("Alasan paling banyak :max karakter.")
    )]
    reason: String,
}

pub async fn store(
    Authenticated(admin): Authenticated<User>,
    Valid(rotation): Valid<Rotation>,
) -> laravel::Result<Redirect> {
    let key = oidc::rotate_key(rotation.revoke_old.unwrap_or_default()).await?;
    AuditEvent::record_admin(&admin, None, "admin_signing_key_rotated", &key.kid, &rotation.reason).await?;

    Ok(Redirect::back().with("status", "Kunci tanda tangan diganti."))
}
