use laravel::cache;
use laravel::config::Section;
use laravel::http::{Request, Response, StatusCode};
use laravel::prelude::*;
use laravel::time::ToSpan;
use serde_json::{Value, json};

use crate::{Account, Audience, SsoConfig, jwt, state};

const LOGOUT: &str = "http://schemas.openid.net/event/backchannel-logout";

/// `POST /api/sso-sas/backchannel-logout`: the platform says someone signed out, as OpenID Connect
/// Back-Channel Logout describes. Every session of theirs here ends, through either client.
pub async fn backchannel_logout<U: Account>(config: Section<SsoConfig>, request: Request) -> laravel::Result<Response> {
    receive::<U>(&config, Audience::Company, logout_token(&request), StatusCode::OK).await
}

/// `POST /api/sso-candidate/backchannel-logout`: the same, sent to the candidates' client.
pub async fn candidate_backchannel_logout<U: Account>(
    config: Section<SsoConfig>,
    request: Request,
) -> laravel::Result<Response> {
    receive::<U>(&config, Audience::Candidate, logout_token(&request), StatusCode::OK).await
}

/// `POST /api/sso-sas/events`: the platform says something changed about an account, as a Security
/// Event Token (RFC 8935).
pub async fn events<U: Account>(config: Section<SsoConfig>, request: Request) -> laravel::Result<Response> {
    receive::<U>(&config, Audience::Company, event_token(&request), StatusCode::ACCEPTED).await
}

/// `POST /api/sso-candidate/events`: the same, sent to the candidates' client.
pub async fn candidate_events<U: Account>(config: Section<SsoConfig>, request: Request) -> laravel::Result<Response> {
    receive::<U>(
        &config,
        Audience::Candidate,
        event_token(&request),
        StatusCode::ACCEPTED,
    )
    .await
}

fn logout_token(request: &Request) -> Option<String> {
    let body = request
        .content()
        .map(|body| String::from_utf8_lossy(body).into_owned())
        .unwrap_or_default();

    url::form_urlencoded::parse(body.as_bytes())
        .find(|(name, _)| name == "logout_token")
        .map(|(_, token)| token.into_owned())
}

fn event_token(request: &Request) -> Option<String> {
    request
        .content()
        .map(|body| String::from_utf8_lossy(body).trim().to_owned())
}

/// A message for the client of this audience. Each client's endpoints take only its own messages.
async fn receive<U: Account>(
    config: &SsoConfig,
    audience: Audience,
    token: Option<String>,
    ok: StatusCode,
) -> laravel::Result<Response> {
    let client = config.door(audience)?;
    let Some(token) = token.filter(|token| !token.is_empty()) else {
        return Ok(refused("The request carries no token."));
    };
    let Some(claims) = jwt::verify(&token, config, client.id).await? else {
        return Ok(refused(
            "The token is not one the platform signed for this application.",
        ));
    };
    let (Some(sub), Some(jti), Some(events)) = (
        claims["sub"].as_str(),
        claims["jti"].as_str(),
        claims["events"].as_object(),
    ) else {
        return Ok(refused("The token lacks a subject, an id, or events."));
    };

    // A message sent twice, by the platform's retry or by someone replaying it, changes things once.
    if cache::add(&format!("sso_sas:seen:{jti}"), true, 1_i64.day()).await? {
        for (name, details) in events {
            apply::<U>(audience, name, sub, details).await?;
        }
    }

    Ok((ok, "").into_response())
}

/// What happened to an account reaches every sign-in of the person; what happened to their access
/// reaches only those through the client that was told.
async fn apply<U: Account>(audience: Audience, event: &str, sub: &str, details: &Value) -> laravel::Result<()> {
    let now = laravel::now().timestamp().as_second();

    match kind(event) {
        "backchannel-logout" => state::revoke(sub, now).await,
        "account-updated" => state::mark_changed(sub).await,
        "account-suspended" => {
            state::revoke(sub, now).await?;
            U::suspended(sub, true).await
        }
        "account-restored" => U::suspended(sub, false).await,
        "account-deleted" => {
            state::revoke(sub, now).await?;
            U::deleted(sub).await
        }
        // A candidate's session holds no tenants, so there is no access of theirs to lose.
        "access-changed" if audience == Audience::Candidate => Ok(()),
        "access-changed" if details["tenants"].as_array().is_some_and(Vec::is_empty) => {
            state::revoke_access(sub, audience, now).await
        }
        // The platform's answer to userinfo is the whole truth: ask it, rather than trust a half-told list.
        "access-changed" => state::mark_access_changed(sub, audience).await,
        // `ping` and anything newer than this package.
        _ => Ok(()),
    }
}

/// `urn:<platform>:event:account-updated` is `account-updated`, whatever the platform is called.
fn kind(event: &str) -> &str {
    if event == LOGOUT {
        return "backchannel-logout";
    }

    event.rsplit_once(":event:").map_or("", |(_, kind)| kind)
}

fn refused(why: &str) -> Response {
    (
        StatusCode::BAD_REQUEST,
        Json(json!({ "err": "invalid_request", "description": why })),
    )
        .into_response()
}
