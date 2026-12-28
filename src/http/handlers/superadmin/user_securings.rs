use laravel::prelude::*;
use laravel::validation::invalid;

use crate::actions::accounts;
use crate::http::handlers::superadmin::protect;
use crate::models::{AuditEvent, User};

#[laravel::input]
#[validate(authenticated)]
pub struct Securing {
    #[validate(
        required.message("Tulis alasannya."),
        min_length(5).message("Alasan paling sedikit :min karakter."),
        max_length(255).message("Alasan paling banyak :max karakter.")
    )]
    reason: String,
    /// The owner's real address, if someone else changed it.
    #[validate(
        email.message("Masukkan alamat email yang valid."),
        max_length(255).message("Email paling banyak :max karakter.")
    )]
    email: Option<String>,
}

/// Takes the account back from whoever got into it.
pub async fn store(
    Authenticated(admin): Authenticated<User>,
    user: User,
    Valid(form): Valid<Securing>,
) -> laravel::Result<Redirect> {
    protect(&user)?;
    let email = user.email.clone();
    if let Some(new_email) = &form.email {
        let taken = User::first_where(User::email.eq(new_email.to_lowercase())).await?;
        if taken.is_some_and(|other| other.id != user.id) {
            invalid!(email => "Alamat ini sudah dipakai akun lain.");
        }
    }

    accounts::secure(user, form.email.as_deref()).await?;
    AuditEvent::record_admin(&admin, None, "admin_user_secured", &email, &form.reason).await?;

    Ok(Redirect::back().with(
        "status",
        "Akun diamankan. Pemiliknya perlu membuat password baru lewat \"Lupa password\".",
    ))
}
