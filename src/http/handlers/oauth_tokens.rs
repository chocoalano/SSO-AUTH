use laravel::model::update;
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde_json::json;

use crate::actions::oauth::{self, Granted, TokenPair, authenticate_client, fingerprint};
use crate::actions::oidc;
use crate::models::{OauthClient, OauthCode, OauthToken, User};

#[laravel::input]
#[validate(anyone)]
pub struct TokenRequest {
    grant_type: Option<String>,
    client_id: Option<String>,
    client_secret: Option<String>,
    code: Option<String>,
    code_verifier: Option<String>,
    redirect_uri: Option<String>,
    refresh_token: Option<String>,
}

#[laravel::input]
#[validate(anyone)]
pub struct RevocationRequest {
    client_id: Option<String>,
    client_secret: Option<String>,
    token: Option<String>,
}

pub async fn store(form: ValidRequest<TokenRequest>) -> laravel::Result<Response> {
    let header = form.request().header("authorization");
    let Some(client) = authenticate_client(header, &form.client_id, &form.client_secret).await? else {
        return Ok(error(401, "invalid_client"));
    };

    let issued = match form.grant_type.as_deref() {
        Some("authorization_code") => redeem_code(&client, &form).await?,
        Some("refresh_token") => rotate(&client, &form).await?,
        _ => return Ok(error(400, "unsupported_grant_type")),
    };

    let Some(issued) = issued else {
        return Ok(error(400, "invalid_grant"));
    };

    let mut answer = json!({
        "access_token": issued.tokens.access_token,
        "refresh_token": issued.tokens.refresh_token,
        "token_type": "Bearer",
        "expires_in": oauth::ACCESS_TOKEN_MINUTES * 60,
    });
    let scope = issued.granted.scope.as_deref();
    if let Some(scope) = scope {
        answer["scope"] = json!(scope);
    }
    if oidc::is_openid(scope) {
        let user = User::find_or_fail(issued.user_id).await?;
        let id_token = oidc::id_token(
            &user,
            &client.client_id,
            scope,
            issued.granted.auth_time,
            issued.nonce.as_deref(),
        )
        .await?;
        answer["id_token"] = json!(id_token);
    }

    Ok(Json(answer).with_header("cache-control", "no-store").into_response())
}

struct Issued {
    tokens: TokenPair,
    user_id: u64,
    granted: Granted,
    /// Only the first ID token of a sign-in repeats the nonce.
    nonce: Option<String>,
}

pub async fn destroy(form: ValidRequest<RevocationRequest>) -> laravel::Result<Response> {
    let header = form.request().header("authorization");
    let Some(client) = authenticate_client(header, &form.client_id, &form.client_secret).await? else {
        return Ok(error(401, "invalid_client"));
    };

    if let Some(token) = &form.token {
        let hash = fingerprint(token);

        update!(OauthToken::query().filter(
            OauthToken::oauth_client_id.eq(client.id)
                & (OauthToken::access_token_hash.eq(&hash) | OauthToken::refresh_token_hash.eq(&hash))
                & OauthToken::revoked_at.is_null()
        ) {
            revoked_at: laravel::now(),
        })
        .await?;
    }

    Ok(Json(json!({})).into_response())
}

async fn redeem_code(client: &OauthClient, form: &TokenRequest) -> laravel::Result<Option<Issued>> {
    let (Some(code), Some(verifier)) = (&form.code, &form.code_verifier) else {
        return Ok(None);
    };
    let query = OauthCode::code_hash.eq(fingerprint(code)) & OauthCode::oauth_client_id.eq(client.id);
    let Some(code) = OauthCode::first_where(query).await? else {
        return Ok(None);
    };

    // Claiming in one statement means two simultaneous requests can't both redeem it...
    let claimed = update!(OauthCode::query().filter(OauthCode::id.eq(code.id) & OauthCode::used_at.is_null()) {
        used_at: laravel::now(),
    })
    .await?;

    if claimed == 0 {
        oauth::revoke_for_client(code.user_id, client.id).await?;

        return Ok(None);
    }

    let is_valid = code.expires_at.is_future()
        && form.redirect_uri.as_ref() == Some(&code.redirect_uri)
        && fingerprint(verifier) == code.code_challenge;

    if !is_valid || !oauth::may_receive_tokens(client, code.user_id).await? {
        return Ok(None);
    }

    let granted = Granted {
        scope: code.scope,
        auth_time: code.auth_time,
    };

    Ok(Some(Issued {
        tokens: oauth::issue_granted_tokens(client.id, code.user_id, &granted).await?,
        user_id: code.user_id,
        granted,
        nonce: code.nonce,
    }))
}

async fn rotate(client: &OauthClient, form: &TokenRequest) -> laravel::Result<Option<Issued>> {
    let Some(refresh_token) = &form.refresh_token else {
        return Ok(None);
    };
    let query =
        OauthToken::refresh_token_hash.eq(fingerprint(refresh_token)) & OauthToken::oauth_client_id.eq(client.id);
    let Some(token) = OauthToken::first_where(query).await? else {
        return Ok(None);
    };

    let is_renewable = token.refresh_expires_at.is_future() && oauth::may_receive_tokens(client, token.user_id).await?;
    let claimed = update!(OauthToken::query().filter(OauthToken::id.eq(token.id) & OauthToken::revoked_at.is_null()) {
        revoked_at: laravel::now(),
        rotated_at: is_renewable.then(laravel::now),
    })
    .await?;

    if claimed == 0 {
        // A rotated token presented again has leaked; one ended by a logout is merely stale...
        if OauthToken::find_or_fail(token.id).await?.rotated_at.is_some() {
            oauth::revoke_for_client(token.user_id, client.id).await?;
        }

        return Ok(None);
    }

    if !is_renewable {
        return Ok(None);
    }

    let granted = Granted {
        scope: token.scope,
        auth_time: token.auth_time,
    };

    Ok(Some(Issued {
        tokens: oauth::issue_granted_tokens(client.id, token.user_id, &granted).await?,
        user_id: token.user_id,
        granted,
        nonce: None,
    }))
}

fn error(status: u16, code: &str) -> Response {
    Json(json!({ "error": code }))
        .with_status(status)
        .with_header("cache-control", "no-store")
        .into_response()
}
