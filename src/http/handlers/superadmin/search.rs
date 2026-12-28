use laravel::prelude::*;
use serde_json::{Value, json};

use crate::models::{OauthClient, Tenant, User};

#[laravel::query]
pub struct Search {
    q: Option<String>,
}

/// For the command palette: a few of each kind matching what was typed.
pub async fn index(Query(search): Query<Search>) -> laravel::Result<Json<Value>> {
    let Some(term) = search.q.as_deref().filter(|term| term.chars().count() >= 2) else {
        return Ok(Json(json!({ "users": [], "tenants": [], "clients": [] })));
    };

    let users: Vec<Value> = User::query()
        .filter(User::name.contains(term) | User::email.contains(term))
        .limit(5)
        .get()
        .await?
        .into_iter()
        .map(|user| json!({ "id": user.id, "name": user.name, "email": user.email }))
        .collect();
    let tenants: Vec<Value> = Tenant::query()
        .filter(Tenant::name.contains(term) | Tenant::slug.contains(term))
        .limit(5)
        .get()
        .await?
        .into_iter()
        .map(|tenant| json!({ "name": tenant.name, "slug": tenant.slug }))
        .collect();
    let clients: Vec<Value> = OauthClient::query()
        .filter(OauthClient::name.contains(term) | OauthClient::client_id.contains(term))
        .limit(5)
        .get()
        .await?
        .into_iter()
        .map(|client| json!({ "id": client.id, "name": client.name, "clientId": client.client_id }))
        .collect();

    Ok(Json(json!({ "users": users, "tenants": tenants, "clients": clients })))
}
