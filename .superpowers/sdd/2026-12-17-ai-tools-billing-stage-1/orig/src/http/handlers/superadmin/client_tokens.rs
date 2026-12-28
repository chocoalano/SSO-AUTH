use laravel::prelude::*;

use crate::actions::oauth;
use crate::http::handlers::superadmin::Justification;
use crate::http::handlers::superadmin::clients::described;
use crate::models::{AuditEvent, OauthClient, User};

/// Signs everyone out of the application.
pub async fn destroy(
    Authenticated(admin): Authenticated<User>,
    oauth_client: OauthClient,
    Valid(why): Valid<Justification>,
) -> laravel::Result<Redirect> {
    oauth::revoke_everyone(oauth_client.id).await?;
    let target = described(&oauth_client);
    AuditEvent::record_admin(&admin, None, "admin_client_tokens_revoked", target, &why.reason).await?;

    Ok(Redirect::back().with("status", "Semua token aplikasi ini dicabut."))
}
