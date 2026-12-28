use laravel::auth::Auth;
use laravel::hash::Password;
use laravel::prelude::*;

use crate::actions::{accounts, passkeys};
use crate::models::User;

#[laravel::input]
#[validate(authenticated)]
pub struct Confirmation {
    #[validate(required.message(":Attribute wajib diisi."), label = "password sekarang")]
    current_password: Password,
}

pub async fn store(
    auth: Auth<User>,
    Authenticated(user): Authenticated<User>,
    session: Session,
    Valid(form): Valid<Confirmation>,
) -> laravel::Result<Response> {
    accounts::confirm_password(&auth, &user, &form.current_password).await?;

    Ok(Json(passkeys::offer_to_add(&user, &session).await?).into_response())
}
