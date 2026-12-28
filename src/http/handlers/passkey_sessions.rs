use laravel::auth::Auth;
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};

use crate::actions::passkeys::{self, Assertion};
use crate::http::handlers::two_factor_challenges;
use crate::models::User;

#[laravel::input]
#[validate(anyone)]
pub struct Answer {
    #[validate(required)]
    credential_id: String,
    #[validate(required)]
    client_data_json: String,
    #[validate(required)]
    authenticator_data: String,
    #[validate(required)]
    signature: String,
    #[serde(default)]
    remember: bool,
}

pub async fn create(session: Session) -> laravel::Result<Response> {
    Ok(Json(passkeys::offer_to_sign_in(&session)?)
        .with_header("cache-control", "no-store")
        .into_response())
}

/// No code is asked for: the device already checked who is holding it, and it only answers this
/// site.
pub async fn store(auth: Auth<User>, session: Session, form: ValidRequest<Answer>) -> laravel::Result<Redirect> {
    let assertion = Assertion {
        credential_id: &form.credential_id,
        client_data_json: &form.client_data_json,
        authenticator_data: &form.authenticator_data,
        signature: &form.signature,
    };
    let Some(user) = passkeys::authenticate(&session, assertion).await? else {
        invalid!(passkey => "Passkey ini tidak dikenali. Coba lagi, atau masuk dengan password.");
    };
    let ip = form.request().ip().to_string();

    two_factor_challenges::complete(&auth, &session, &user, form.remember, Some(ip)).await
}
