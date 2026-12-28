use laravel::auth::Passwords;
use laravel::hash::Password;
use laravel::inertia::{self, Page, props};
use laravel::model::update;
use laravel::prelude::*;
use laravel::rate_limit;

use crate::actions::{account_lifecycle, accounts, oauth, social};
use crate::http::handlers::sessions;
use crate::models::{AuditEvent, User};

#[laravel::input]
#[validate(anyone)]
pub struct PasswordReset {
    #[validate(required.message(":Attribute wajib diisi."))]
    token: String,
    #[transform(lowercase)]
    #[validate(
        required.message(":Attribute wajib diisi."),
        email.message("Masukkan alamat email yang valid."),
        label = "email"
    )]
    email: String,
    #[validate(
        required.message(":Attribute wajib diisi."),
        password.message("Password minimal 8 karakter."),
        confirmed.message("Ulangan password tidak sama."),
        label = "password"
    )]
    password: Password,
}

#[laravel::query]
pub struct ResetLink {
    #[default]
    email: String,
}

#[laravel::auth::page(reset_password)]
pub async fn create(Params(token): Params<String>, Query(link): Query<ResetLink>) -> Page {
    inertia::render("auth/ResetPassword", props! { token => token, email => link.email })
}

pub async fn store(passwords: Passwords<User>, Valid(form): Valid<PasswordReset>) -> laravel::Result<Redirect> {
    let mut user = passwords.reset(&form.email, &form.token, &form.password).await?;

    // The reset link proves who owns the address; providers added before that proof may not be theirs.
    if user.email_verified_at.is_none() {
        social::forget_connections(&user).await?;
        update!(user {
            email_verified_at: laravel::now()
        })
        .await?;
    }

    oauth::revoke_all(user.id).await?;
    account_lifecycle::cancel_email_change(user.id).await?;
    AuditEvent::record(user.id, "password_reset", None).await?;
    rate_limit::clear(&sessions::account_key(&user.email)).await?;
    accounts::announce_new_password(
        &user,
        "Password diatur ulang",
        "Password akun Anda baru saja diatur ulang lewat tautan email.",
    )
    .await?;

    Ok(Redirect::to("/login").with("status", "Password sudah diganti. Silakan masuk."))
}
