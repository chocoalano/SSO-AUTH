use laravel::auth::Auth;
use laravel::hash::Password;
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};

use crate::actions::accounts;
use crate::actions::passkeys::{self, NewKey};
use crate::models::{Passkey, User};

#[laravel::input]
#[validate(authenticated)]
pub struct NewPasskey {
    #[validate(
        required.message("Beri nama perangkat ini."),
        max_length(80).message("Nama paling banyak :max karakter.")
    )]
    name: String,
    #[validate(required)]
    client_data_json: String,
    #[validate(required)]
    authenticator_data: String,
    #[validate(required)]
    public_key: String,
    algorithm: i64,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Removal {
    #[validate(required.message(":Attribute wajib diisi."), label = "password sekarang")]
    current_password: Password,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    session: Session,
    form: ValidRequest<NewPasskey>,
) -> laravel::Result<Redirect> {
    let key = NewKey {
        name: &form.name,
        client_data_json: &form.client_data_json,
        authenticator_data: &form.authenticator_data,
        public_key: &form.public_key,
        algorithm: form.algorithm,
    };
    let ip = form.request().ip().to_string();

    if !passkeys::add(&user, &session, key, ip).await? {
        invalid!(passkey => "Passkey tidak bisa disimpan. Coba tambahkan lagi.");
    }

    Ok(Redirect::back().with("status", "Passkey ditambahkan."))
}

pub async fn destroy(
    auth: Auth<User>,
    Authenticated(user): Authenticated<User>,
    passkey: Passkey,
    form: ValidRequest<Removal>,
) -> laravel::Result<Redirect> {
    laravel::abort_if(passkey.user_id != user.id, 404)?;
    accounts::confirm_password(&auth, &user, &form.current_password).await?;
    passkeys::remove(&user, passkey, form.request().ip().to_string()).await?;

    Ok(Redirect::back().with("status", "Passkey dihapus."))
}
