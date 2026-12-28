use laravel::prelude::*;

use crate::actions::oauth;
use crate::http::handlers::superadmin::Justification;
use crate::http::handlers::superadmin::clients::described;
use crate::models::{AuditEvent, OauthClient, User};

pub async fn store(
    Authenticated(admin): Authenticated<User>,
    oauth_client: OauthClient,
    Valid(why): Valid<Justification>,
) -> laravel::Result<Redirect> {
    let target = described(&oauth_client);
    oauth::disable(oauth_client).await?;
    AuditEvent::record_admin(&admin, None, "admin_client_disabled", target, &why.reason).await?;

    Ok(Redirect::back().with("status", "Aplikasi dinonaktifkan."))
}

pub async fn destroy(
    Authenticated(admin): Authenticated<User>,
    oauth_client: OauthClient,
    Valid(why): Valid<Justification>,
) -> laravel::Result<Redirect> {
    let target = described(&oauth_client);
    oauth::enable(oauth_client).await?;
    AuditEvent::record_admin(&admin, None, "admin_client_enabled", target, &why.reason).await?;

    Ok(Redirect::back().with("status", "Aplikasi diaktifkan lagi."))
}
