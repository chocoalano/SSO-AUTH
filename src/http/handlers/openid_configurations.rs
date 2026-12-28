use laravel::prelude::*;

use crate::actions::oidc;

pub async fn show() -> Response {
    Json(oidc::discovery()).into_response()
}
