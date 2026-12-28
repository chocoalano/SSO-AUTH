use laravel::prelude::*;
use serde_json::{Value, json};

use crate::actions::oauth::token_owner;
use crate::actions::{access, oidc, tenants};

pub async fn show(request: Request) -> laravel::Result<Response> {
    let Some((user, client, scope)) = token_owner(request.bearer_token()).await? else {
        return Ok(invalid_token());
    };

    let mut claims = Value::Object(oidc::claims_about(&user, scope.as_deref()));
    // Which application the token was issued to, so one can't be passed off at another.
    claims["aud"] = json!(client.client_id);

    if let Some(code) = &client.app_code {
        let granting: Vec<Value> = tenants::granting(user.id, code)
            .await?
            .into_iter()
            .map(|(tenant, role, permissions)| {
                json!({
                    "id": tenant.public_id,
                    "slug": tenant.slug,
                    "name": tenant.name,
                    "role": role,
                    "app_role": access::level_of(&permissions),
                    "permissions": permissions,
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
