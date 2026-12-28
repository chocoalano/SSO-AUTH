use laravel::auth::EmailVerification;
use laravel::inertia::{self, props};
use laravel::prelude::*;
use laravel::validation::ValidRequest;

use crate::actions::accounts as account_emails;
use crate::actions::social as accounts;
use crate::http::handlers::registrations;
use crate::models::User;
use crate::social::Identity;

/// Where the provider's answer waits while we ask for an email address.
pub const PENDING: &str = "social_pending";

#[laravel::input]
#[validate(anyone)]
pub struct Completion {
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
}

pub async fn create(session: Session) -> Response {
    let Some(identity) = session.get::<Identity>(PENDING) else {
        return Redirect::to("/login").into_response();
    };

    inertia::render(
        "auth/CompleteRegistration",
        props! {
            provider => identity.network.label(),
            name => identity.name,
            email => identity.email,
        },
    )
    .into_response()
}

/// Answers the same whether or not the address is taken, like registering with a password.
pub async fn store(
    session: Session,
    verification: EmailVerification<User>,
    form: ValidRequest<Completion>,
) -> laravel::Result<Redirect> {
    let Some(identity) = session.pull::<Identity>(PENDING) else {
        return Ok(Redirect::to("/login"));
    };

    match User::first_where(User::email.eq(&form.email)).await? {
        Some(owner) => account_emails::announce_existing(&owner).await?,
        None => {
            let user = accounts::register(&identity, &form.name, &form.email).await?;
            account_emails::send_verification_link(&verification, &user).await?;
        }
    }

    Ok(registrations::check_your_inbox(&form.email))
}
