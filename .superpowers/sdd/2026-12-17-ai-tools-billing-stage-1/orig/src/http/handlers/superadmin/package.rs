use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde_json::json;

use crate::actions::oidc;
use crate::http::handlers::superadmin::shell;
use crate::models::User;

/// How a developer connects an application with the `sso-sas` package. Only the operator sees it,
/// with this platform's own addresses filled in.
pub async fn show(Authenticated(admin): Authenticated<User>, session: Session) -> Page {
    let discovery = oidc::discovery();

    inertia::render(
        "superadmin/Package",
        props! {
            admin => shell(&admin, &session),
            platform => json!({
                "url": oidc::issuer(),
                "authorize": discovery["authorization_endpoint"],
                "token": discovery["token_endpoint"],
                "userinfo": discovery["userinfo_endpoint"],
                "keys": discovery["jwks_uri"],
                "logout": discovery["end_session_endpoint"],
            }),
        },
    )
}
