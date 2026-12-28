use laravel::prelude::*;
use laravel::validation::invalid;

use crate::actions::oauth;
use crate::http::handlers::superadmin::clients::{SECRET, described};
use crate::models::{AuditEvent, OauthClient, User};

#[laravel::input]
#[validate(authenticated)]
pub struct Rotation {
    /// The old secret leaked, so it stops now instead of in a day.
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
    oauth_client: OauthClient,
    Valid(rotation): Valid<Rotation>,
) -> laravel::Result<Redirect> {
    if oauth_client.secret_hash.is_none() {
        invalid!(client => "Aplikasi publik tidak punya secret.");
    }

    let target = described(&oauth_client);
    let page = format!("/superadmin/clients/{}", oauth_client.id);
    let secret = oauth::rotate_secret(oauth_client, rotation.revoke_old.unwrap_or_default()).await?;
    AuditEvent::record_admin(&admin, None, "admin_client_secret_rotated", target, &rotation.reason).await?;

    Ok(Redirect::to(page)
        .with("status", "Secret baru dibuat.")
        .with(SECRET, secret))
}
