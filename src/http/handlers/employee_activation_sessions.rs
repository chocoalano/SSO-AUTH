use laravel::prelude::*;

/// Behind `Authenticate`: opening it signed out leads to the login page and back, and from here to
/// the signed activation link, which checks the signature itself.
pub async fn show(Params(id): Params<u64>, request: Request) -> Redirect {
    let url = request.full_url();
    let query = url.split_once('?').map(|(_, query)| query).unwrap_or_default();

    Redirect::to(format!("/activate/{id}?{query}"))
}
