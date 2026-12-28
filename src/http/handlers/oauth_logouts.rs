use laravel::auth::Auth;
use laravel::inertia::{self, props};
use laravel::prelude::*;
use url::Url;

use crate::actions::{oauth, oidc};
use crate::models::{AuditEvent, OauthClient, User};

#[laravel::query]
pub struct LogoutLink {
    client_id: Option<String>,
    post_logout_redirect_uri: Option<String>,
    id_token_hint: Option<String>,
    state: Option<String>,
}

#[laravel::input]
#[validate(anyone)]
pub struct LogoutConfirmation {
    client_id: Option<String>,
    post_logout_redirect_uri: Option<String>,
    state: Option<String>,
}

/// Asks first, so another site can't sign someone out just by linking here.
pub async fn show(auth: Auth<User>, Query(link): Query<LogoutLink>) -> laravel::Result<Response> {
    let client_id = match &link.client_id {
        Some(client_id) => Some(client_id.clone()),
        None => hinted_client(link.id_token_hint.as_deref()).await?,
    };
    let client = find_client(&client_id).await?;

    if !auth.check().await? {
        let destination = destination(client.as_ref(), &link.post_logout_redirect_uri, &link.state)?;

        return Ok(inertia::location(&destination)?.into_response());
    }

    Ok(inertia::render(
        "oauth/Logout",
        props! {
            application => client.map(|client| client.name),
            clientId => client_id,
            postLogoutRedirectUri => link.post_logout_redirect_uri,
            state => link.state,
        },
    )
    .into_response())
}

pub async fn store(auth: Auth<User>, Valid(form): Valid<LogoutConfirmation>) -> laravel::Result<Response> {
    if let Some(user) = auth.user().await? {
        oauth::revoke_all(user.id).await?;
        AuditEvent::record(user.id, "logout", None).await?;
        auth.logout().await?;
        inertia::clear_history()?;
    }

    let client = find_client(&form.client_id).await?;
    let destination = destination(client.as_ref(), &form.post_logout_redirect_uri, &form.state)?;

    Ok(inertia::location(&destination)?.into_response())
}

async fn find_client(client_id: &Option<String>) -> laravel::Result<Option<OauthClient>> {
    match client_id {
        Some(client_id) => {
            OauthClient::first_where(OauthClient::client_id.eq(client_id) & OauthClient::disabled_at.is_null()).await
        }
        None => Ok(None),
    }
}

/// The application named by an ID token ESAS signed for it earlier.
async fn hinted_client(hint: Option<&str>) -> laravel::Result<Option<String>> {
    let Some(hint) = hint else {
        return Ok(None);
    };
    let claims = oidc::read_own(hint).await?;

    Ok(claims.and_then(|claims| claims["aud"].as_str().map(str::to_owned)))
}

fn destination(
    client: Option<&OauthClient>,
    requested: &Option<String>,
    state: &Option<String>,
) -> laravel::Result<String> {
    let Some(registered) = client
        .and_then(|client| client.post_logout_redirect_uri.as_ref())
        .filter(|registered| requested.as_ref() == Some(*registered))
    else {
        return Ok("/login".to_owned());
    };
    let Some(state) = state else {
        return Ok(registered.clone());
    };

    let mut url = Url::parse(registered)?;
    url.query_pairs_mut().append_pair("state", state);

    Ok(url.into())
}
