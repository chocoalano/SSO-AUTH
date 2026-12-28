use laravel::auth::Passwords;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::actions::accounts;
use crate::models::User;

#[laravel::input]
#[validate(anyone)]
pub struct ResetLinkRequest {
    #[transform(lowercase)]
    #[validate(
        required.message(":Attribute wajib diisi."),
        email.message("Masukkan alamat email yang valid."),
        label = "email"
    )]
    email: String,
}

pub async fn create() -> Page {
    inertia::render("auth/ForgotPassword", props! {})
}

pub async fn store(passwords: Passwords<User>, Valid(form): Valid<ResetLinkRequest>) -> laravel::Result<Redirect> {
    accounts::send_password_reset_link(&passwords, &form.email).await?;

    Ok(Redirect::back().with("status", "Jika email itu terdaftar, tautan reset sudah kami kirim."))
}
