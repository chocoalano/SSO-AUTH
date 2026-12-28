use laravel::auth::EmailVerification;
use laravel::hash::{self, Password};
use laravel::inertia::{self, Page, props};
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::ValidRequest;

use crate::actions::accounts;
use crate::models::{AuditEvent, User};
use crate::social;

#[laravel::input]
#[validate(anyone)]
pub struct Registration {
    #[validate(
        required.message(":Attribute wajib diisi."),
        max_length(255).message(":Attribute paling banyak :max karakter."),
        label = "nama"
    )]
    name: String,
    #[transform(lowercase)]
    #[validate(
        required.message(":Attribute wajib diisi."),
        email.message("Masukkan alamat email yang valid."),
        max_length(255).message(":Attribute paling banyak :max karakter."),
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

pub async fn create() -> Page {
    inertia::render("auth/Register", props! { providers => social::choices() })
}

/// Answers the same whether or not the address is taken, so the form can't be used to find out who
/// has an account. Whoever owns the inbox learns the rest.
pub async fn store(
    verification: EmailVerification<User>,
    form: ValidRequest<Registration>,
) -> laravel::Result<Redirect> {
    // Hashed before looking, or a taken address would answer noticeably faster.
    let password = hash::make(&form.password).await?;

    match User::first_where(User::email.eq(&form.email)).await? {
        Some(owner) => accounts::announce_existing(&owner).await?,
        None => {
            let user = create!(User {
                name: &form.name,
                email: &form.email,
                password: password,
            })
            .await?;
            AuditEvent::record(user.id, "register", Some(form.request().ip().to_string())).await?;
            accounts::send_verification_link(&verification, &user).await?;
        }
    }

    Ok(check_your_inbox(&form.email))
}

pub fn check_your_inbox(email: &str) -> Redirect {
    Redirect::to("/login").with(
        "status",
        format!("Cek email {email} untuk melanjutkan, lalu masuk di sini."),
    )
}
