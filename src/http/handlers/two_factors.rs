use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};

use crate::actions::{accounts, two_factor};
use crate::models::{AuditEvent, User};

#[laravel::input]
#[validate(authenticated)]
pub struct Removal {
    code: Option<String>,
}

/// Starts setup: the account page then shows the secret to scan.
pub async fn store(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Redirect> {
    two_factor::begin_setup(&mut user).await?;

    Ok(Redirect::back())
}

/// Turns two-factor off, or drops a setup that was never confirmed.
pub async fn destroy(
    Authenticated(mut user): Authenticated<User>,
    form: ValidRequest<Removal>,
) -> laravel::Result<Redirect> {
    if !user.has_two_factor() {
        two_factor::disable(&mut user).await?;

        return Ok(Redirect::back());
    }

    let ip = form.request().ip().to_string();
    let Some(code) = &form.code else {
        invalid!(code => "Masukkan kode.");
    };
    if two_factor::check(&user, code, Some(ip.clone())).await?.is_none() {
        invalid!(code => "Kode salah atau sudah dipakai.");
    }

    two_factor::disable(&mut user).await?;
    AuditEvent::record(user.id, "mfa_disabled", Some(ip)).await?;
    accounts::notify(
        &user,
        "Verifikasi dua langkah dimatikan",
        "Akun Anda sekarang hanya dilindungi password.",
    )
    .await?;

    Ok(Redirect::back().with("status", "Verifikasi dua langkah dimatikan."))
}
