use laravel::auth::Auth;
use laravel::hash::Password;
use laravel::prelude::*;

use crate::actions::{account_lifecycle, accounts};
use crate::models::User;

#[laravel::input]
#[validate(authenticated)]
pub struct NewEmail {
    #[transform(lowercase)]
    #[validate(
        required.message(":Attribute wajib diisi."),
        email.message("Masukkan alamat email yang valid."),
        max_length(255).message(":Attribute paling banyak :max karakter."),
        label = "email"
    )]
    email: String,
    #[validate(required.message(":Attribute wajib diisi."), label = "password sekarang")]
    current_password: Password,
}

pub async fn store(
    auth: Auth<User>,
    Authenticated(user): Authenticated<User>,
    Valid(form): Valid<NewEmail>,
) -> laravel::Result<Redirect> {
    accounts::confirm_password(&auth, &user, &form.current_password).await?;
    let status = format!(
        "Tautan konfirmasi dikirim ke {}. Email berubah setelah tautan itu dibuka.",
        form.email
    );
    if form.email != user.email {
        account_lifecycle::request_email_change(user, &form.email).await?;
    }

    Ok(Redirect::back().with("status", status))
}

/// The link in the email, opened by the signed-in owner of the account.
pub async fn update(
    Authenticated(user): Authenticated<User>,
    Params(token): Params<String>,
    request: Request,
) -> laravel::Result<Redirect> {
    account_lifecycle::confirm_email_change(user, &token, request.ip().to_string()).await?;

    Ok(Redirect::to("/account").with("status", "Email akun sudah diganti."))
}

pub async fn destroy(Authenticated(user): Authenticated<User>) -> laravel::Result<Redirect> {
    account_lifecycle::cancel_email_change(user.id).await?;

    Ok(Redirect::back().with("status", "Permintaan ganti email dibatalkan."))
}
