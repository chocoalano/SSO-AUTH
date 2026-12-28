use laravel::auth::Auth;
use laravel::inertia::{self, props};
use laravel::prelude::*;
use url::Url;

use crate::actions::oauth::{self, Granted};
use crate::actions::{oidc, two_factor};
use crate::models::{OauthClient, User};

#[laravel::query]
pub struct AuthorizationRequest {
    response_type: Option<String>,
    client_id: Option<String>,
    redirect_uri: Option<String>,
    state: Option<String>,
    code_challenge: Option<String>,
    code_challenge_method: Option<String>,
    scope: Option<String>,
    nonce: Option<String>,
    prompt: Option<String>,
    max_age: Option<i64>,
}

/// Not behind the authentication middleware: an application asking silently (`prompt=none`) has to
/// get an answer back rather than a login page.
pub async fn create(auth: Auth<User>, session: Session, request: Request) -> laravel::Result<Response> {
    let ask: AuthorizationRequest = request.query().await?;
    let client = match &ask.client_id {
        Some(client_id) => OauthClient::first_where(OauthClient::client_id.eq(client_id)).await?,
        None => None,
    };

    // Until both are known to be registered, an error must not be sent anywhere...
    let (Some(client), Some(redirect_uri)) = (client, &ask.redirect_uri) else {
        return Ok(invalid_application());
    };
    if client.disabled_at.is_some() || !client.allows_redirect_to(redirect_uri) {
        return Ok(invalid_application());
    }

    let answer = |name: &str, value: &str| -> laravel::Result<Response> {
        let mut callback = Url::parse(redirect_uri)?;
        callback
            .query_pairs_mut()
            .append_pair(name, value)
            .append_pair("iss", &oidc::issuer());
        if let Some(state) = &ask.state {
            callback.query_pairs_mut().append_pair("state", state);
        }

        Ok(inertia::location(callback.as_str())?.into_response())
    };

    if ask.response_type.as_deref() != Some("code") {
        return answer("error", "unsupported_response_type");
    }
    let challenge = ask
        .code_challenge
        .as_deref()
        .filter(|_| ask.code_challenge_method.as_deref() == Some("S256"))
        .filter(|challenge| challenge.len() == 43);
    let (Some(challenge), Some(_)) = (challenge, &ask.state) else {
        return answer("error", "invalid_request");
    };

    let asks_for = |value: &str| {
        ask.prompt
            .as_deref()
            .is_some_and(|prompt| prompt.split_whitespace().any(|asked| asked == value))
    };
    let is_silent = asks_for("none");
    let here = Url::parse(&request.full_url())?;
    let here = format!("{}?{}", here.path(), here.query().unwrap_or_default());

    let Some(user) = auth.user().await? else {
        if is_silent {
            return answer("error", "login_required");
        }

        return Ok(come_back_after(&session, here, "/login"));
    };
    if user.email_verified_at.is_none() {
        if is_silent {
            return answer("error", "interaction_required");
        }

        return Ok(come_back_after(&session, here, "/verify-email"));
    }
    if two_factor::is_owed_by(&user).await? {
        if is_silent {
            return answer("error", "interaction_required");
        }

        return Ok(Redirect::to("/account").into_response());
    }
    if !oauth::is_open_to(&client, user.id).await? {
        return answer("error", "access_denied");
    }

    let signed_in_at: Option<i64> = session.get(oidc::AUTH_TIME);
    let now = laravel::now().timestamp().as_second();
    let is_too_old = ask
        .max_age
        .is_some_and(|max_age| signed_in_at.is_none_or(|at| now - at > max_age));

    if asks_for("login") || is_too_old {
        if is_silent {
            return answer("error", "login_required");
        }

        return Ok(inertia::render(
            "oauth/Reauthenticate",
            props! { application => &client.name, continueTo => here },
        )
        .into_response());
    }

    let granted = Granted {
        scope: ask.scope.as_deref().map(supported),
        auth_time: signed_in_at,
    };
    let code = oauth::issue_code(
        &client,
        user.id,
        redirect_uri,
        challenge,
        ask.nonce.as_deref(),
        &granted,
    )
    .await?;

    answer("code", &code)
}

/// Scopes ESAS doesn't know are ignored, as OpenID Connect asks.
fn supported(scope: &str) -> String {
    scope
        .split_whitespace()
        .filter(|requested| oidc::SCOPES.contains(requested))
        .collect::<Vec<_>>()
        .join(" ")
}

fn come_back_after(session: &Session, here: String, page: &str) -> Response {
    // Where `Redirect::intended` looks.
    session.put("url.intended", here);

    Redirect::to(page).into_response()
}

fn invalid_application() -> Response {
    inertia::render("oauth/Error", props! {})
        .with_status(400)
        .into_response()
}
