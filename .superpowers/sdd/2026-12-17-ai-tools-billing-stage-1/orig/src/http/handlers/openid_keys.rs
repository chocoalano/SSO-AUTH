use laravel::prelude::*;

use crate::actions::oidc;

pub async fn index() -> laravel::Result<Response> {
    Ok(Json(oidc::jwks().await?)
        .with_header("cache-control", "public, max-age=300")
        .into_response())
}
