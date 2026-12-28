use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::validation::ValidRequest;
use serde_json::json;

use crate::actions::app_grants::{self, RevokeOutcome, Who};
use crate::http::handlers::app_access::{application_client, error, invalid_client, open_tenant};

#[laravel::input]
#[validate(anyone)]
pub struct Revocation {
    sub: Option<String>,
    email: Option<String>,
    /// Who pressed the button, for the record. It grants nothing, so it isn't proved.
    actor: Option<String>,
}

/// Needs no one's token: it may run from a queue long after they signed out.
pub async fn store(Params(tenant): Params<String>, form: ValidRequest<Revocation>) -> laravel::Result<Response> {
    let Some(client) = application_client(form.request().header("authorization")).await? else {
        return Ok(invalid_client());
    };
    rate_limit::attempt(&format!("app-access-revoke:{}", client.id), Limit::per_minute(300)).await??;

    let code = client.app_code.as_deref().or_abort(403)?;
    let tenant = match open_tenant(&tenant, code).await? {
        Ok(tenant) => tenant,
        Err(refusal) => return Ok(refusal),
    };
    let who = match (&form.sub, &form.email) {
        (Some(sub), _) => Who::Sub(sub.clone()),
        (None, Some(email)) => Who::Email(email.trim().to_lowercase()),
        (None, None) => return Ok(error(422, "missing_person", "Sebutkan sub atau email.")),
    };
    let actor = match &form.actor {
        Some(sub) => app_grants::user_by_sub(sub).await?,
        None => None,
    };
    // Someone from another organization must not appear in this one's log.
    let actor = match actor {
        Some(user) => tenant.role_of(&user).await?.map(|_| user),
        None => None,
    };

    Ok(match app_grants::revoke(&tenant, &client, actor.as_ref(), who).await? {
        RevokeOutcome::Protected => error(
            422,
            "protected",
            "Akses pemilik dan admin hanya bisa dicabut dari console.",
        ),
        outcome => Json(json!({ "revoked": outcome == RevokeOutcome::Revoked })).into_response(),
    })
}
