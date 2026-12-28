use laravel::prelude::*;
use serde_json::{Value, json};

use crate::actions::oauth::token_owner;
use crate::actions::{oidc, tenants};

pub async fn show(request: Request) -> laravel::Result<Response> {
    let Some((user, client, scope)) = token_owner(request.bearer_token()).await? else {
        return Ok(invalid_token());
    };

    let mut claims = Value::Object(oidc::claims_about(&user, scope.as_deref()));
    // Which application the token was issued to, so one can't be passed off at another.
    claims["aud"] = json!(client.client_id);
    if client.app_code.is_some() {
        // Signing in already asked for the code from anyone who has it switched on...
        claims["two_factor"] = json!(user.has_two_factor());

        let granting: Vec<Value> = tenants::granting_to(&client, user.id)
            .await?
            .into_iter()
            .map(|grant| {
                json!({
                    "id": grant.tenant.public_id,
                    "slug": grant.tenant.slug,
                    "name": grant.tenant.name,
                    "role": grant.role,
                    "app_role": grant.level,
                    "permissions": grant.permissions,
                })
            })
            .collect();

        // The user lost access since the token was issued...
        if granting.is_empty() {
            return Ok(invalid_token());
        }

        claims["tenants"] = Value::Array(granting);
    }

    Ok(Json(claims).with_header("cache-control", "no-store").into_response())
}

fn invalid_token() -> Response {
    Json(json!({ "error": "invalid_token" }))
        .with_status(401)
        .with_header("www-authenticate", "Bearer error=\"invalid_token\"")
        .into_response()
}
