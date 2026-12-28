use laravel::auth::Auth;
use laravel::hash::Password;
use laravel::prelude::*;

use crate::actions::{account_lifecycle, accounts, oauth};
use crate::models::{AuditEvent, User};

#[laravel::input]
#[validate(authenticated)]
pub struct NewPassword {
    #[validate(
        required.message(":Attribute wajib diisi."),
        current_password.message("Password sekarang salah."),
        label = "password sekarang"
    )]
    current_password: Password,
    #[validate(
        required.message(":Attribute wajib diisi."),
        password.message("Password minimal 8 karakter."),
        confirmed.message("Ulangan password tidak sama."),
        label = "password"
    )]
    password: Password,
}

pub async fn update(
    auth: Auth<User>,
    Authenticated(user): Authenticated<User>,
    Valid(form): Valid<NewPassword>,
) -> laravel::Result<Redirect> {
    auth.update_password(&form.password).await?;
    oauth::revoke_all(user.id).await?;
    account_lifecycle::cancel_email_change(user.id).await?;
    AuditEvent::record(user.id, "password_changed", None).await?;
    accounts::announce_new_password(
        &user,
        "Password diganti",
        "Password akun Anda baru saja diganti dari halaman akun.",
    )
    .await?;

    Ok(Redirect::back().with("status", "Password diganti. Perangkat lain sudah dikeluarkan."))
}
