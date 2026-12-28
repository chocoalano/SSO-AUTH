use laravel::prelude::*;
use laravel::validation::invalid;

use crate::actions::social as accounts;
use crate::models::User;
use crate::social::Network;

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    Params(network): Params<Network>,
) -> laravel::Result<Redirect> {
    let label = network.label();

    if !accounts::unlink(&user, network).await? {
        invalid!(social => format!("{label} satu-satunya cara Anda masuk. Buat password dulu lewat Lupa password."));
    }

    Ok(Redirect::back().with("status", format!("{label} diputus.")))
}
