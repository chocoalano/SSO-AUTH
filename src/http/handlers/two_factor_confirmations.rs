use laravel::auth::Auth;
use laravel::hash::Password;
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};

use crate::actions::{accounts, oauth, two_factor};
use crate::models::{AuditEvent, User};

#[laravel::input]
#[validate(authenticated)]
pub struct Confirmation {
    #[validate(required.message("Masukkan kode."))]
    code: String,
    /// Asked of accounts that have one, so an unlocked screen isn't enough to lock the owner out.
    current_password: Option<Password>,
}

pub async fn store(
    auth: Auth<User>,
    Authenticated(mut user): Authenticated<User>,
    form: ValidRequest<Confirmation>,
) -> laravel::Result<Redirect> {
    let password = match (&user.password, &form.current_password) {
        (None, _) => None,
        (Some(_), Some(password)) if auth.validate(&user.email, password).await?.is_some() => Some(password),
        (Some(_), _) => invalid!(current_password => "Password sekarang salah."),
    };
    let Some(codes) = two_factor::confirm(&mut user, &form.code).await? else {
        invalid!(code => "Kode salah. Pastikan jam di ponsel Anda tepat.");
    };

    // Whatever was signed in before now never passed the second step...
    if let Some(password) = password {
        auth.update_password(password).await?;
    }
    oauth::revoke_all(user.id).await?;
    AuditEvent::record(user.id, "mfa_enabled", Some(form.request().ip().to_string())).await?;
    accounts::notify(
        &user,
        "Verifikasi dua langkah aktif",
        "Mulai sekarang, masuk ke akun Anda memerlukan kode dari aplikasi authenticator.",
    )
    .await?;

    Ok(Redirect::back()
        .with("recovery_codes", &codes)
        .with("status", "Verifikasi dua langkah aktif."))
}
