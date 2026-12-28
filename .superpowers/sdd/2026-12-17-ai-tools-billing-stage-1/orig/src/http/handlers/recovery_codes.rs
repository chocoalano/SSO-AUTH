use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};

use crate::actions::two_factor;
use crate::models::{AuditEvent, User};

#[laravel::input]
#[validate(authenticated)]
pub struct Proof {
    #[validate(required.message("Masukkan kode."))]
    code: String,
}

pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    form: ValidRequest<Proof>,
) -> laravel::Result<Redirect> {
    laravel::abort_if(!user.has_two_factor(), 404)?;
    let ip = form.request().ip().to_string();
    if two_factor::check(&user, &form.code, Some(ip.clone())).await?.is_none() {
        invalid!(code => "Kode salah atau sudah dipakai.");
    }

    let codes = two_factor::regenerate_codes(&mut user).await?;
    AuditEvent::record(user.id, "mfa_recovery_regenerated", Some(ip)).await?;

    Ok(Redirect::back()
        .with("recovery_codes", &codes)
        .with("status", "Kode cadangan baru dibuat. Yang lama tidak berlaku."))
}
