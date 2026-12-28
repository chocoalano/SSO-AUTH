//! What applications call to let their tenant's people in.

use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::str::Uuid;
use laravel::validation::ValidRequest;
use serde_json::{Value, json};

use crate::actions::app_grants::{self, GrantOutcome};
use crate::actions::oauth::{authenticate_client, token_owner};
use crate::actions::{billing, tenants};
use crate::models::{ApplicationStatus, OauthClient, Tenant, TenantApplication, TenantStatus, User};
use crate::support::catalog::Catalog;

#[laravel::input]
#[validate(anyone)]
pub struct AccessRequest {
    actor_token: Option<String>,
    #[validate(
        required.message("Pilih minimal satu orang."),
        max_items(100).message("Paling banyak :max orang per permintaan.")
    )]
    people: Vec<Person>,
}

#[laravel::input]
pub struct Person {
    email: Option<String>,
    name: Option<String>,
}

pub async fn store(Params(tenant): Params<String>, form: ValidRequest<AccessRequest>) -> laravel::Result<Response> {
    let Some(client) = application_client(form.request().header("authorization")).await? else {
        return Ok(invalid_client());
    };
    rate_limit::attempt(&format!("app-access-grant:{}", client.id), Limit::per_minute(60)).await??;

    let Some(actor) = actor(&client, form.actor_token.as_deref()).await? else {
        return Ok(error(401, "invalid_actor", "Sesi pengguna tidak berlaku. Masuk ulang."));
    };
    let code = client.app_code.as_deref().or_abort(403)?;
    let tenant = match open_tenant(&tenant, code).await? {
        Ok(tenant) => tenant,
        Err(refusal) => return Ok(refusal),
    };
    let may_act = tenants::granting(actor.id, code)
        .await?
        .iter()
        .any(|(granting, role, _)| granting.id == tenant.id && role.uses_console());
    if !may_act {
        return Ok(error(
            403,
            "actor_not_allowed",
            "Anda tidak boleh memberi akses di organisasi ini.",
        ));
    }

    let mut results = Vec::new();
    for person in &form.people {
        let email = person.email.as_deref().unwrap_or_default().trim().to_lowercase();
        let name = person.name.as_deref().unwrap_or_default().trim();
        let outcome = app_grants::grant(&tenant, &client, &actor, &email, name).await?;
        results.push(result(email, outcome));
    }

    Ok(Json(json!({ "results": results })).into_response())
}

/// The client behind `Basic` credentials. A public client proves nothing, and one without an
/// application has nothing to give.
pub(super) async fn application_client(authorization: Option<&str>) -> laravel::Result<Option<OauthClient>> {
    Ok(authenticate_client(authorization, &None, &None)
        .await?
        .filter(|client| client.secret_hash.is_some() && client.app_code.is_some()))
}

pub(super) fn invalid_client() -> Response {
    error(401, "invalid_client", "Kredensial aplikasi tidak valid.")
}

/// The person behind the token, if it was issued to this very client.
pub(super) async fn actor(client: &OauthClient, token: Option<&str>) -> laravel::Result<Option<User>> {
    Ok(token_owner(token)
        .await?
        .filter(|(_, issued_to, _)| issued_to.id == client.id)
        .map(|(user, _, _)| user))
}

/// The tenant, when it has the application running, paid for and allowed to manage access.
pub(super) async fn open_tenant(public_id: &str, code: &str) -> laravel::Result<Result<Tenant, Response>> {
    let unavailable = || {
        error(
            403,
            "application_unavailable",
            "Aplikasi ini tidak tersedia untuk organisasi tersebut.",
        )
    };
    let Ok(public_id) = public_id.parse::<Uuid>() else {
        return Ok(Err(unavailable()));
    };
    let Some(tenant) = Tenant::first_where(Tenant::public_id.eq(public_id)).await? else {
        return Ok(Err(unavailable()));
    };
    let application = TenantApplication::first_where(
        TenantApplication::tenant_id.eq(tenant.id)
            & TenantApplication::app_code.eq(code)
            & TenantApplication::status.eq(ApplicationStatus::Active)
            & TenantApplication::disabled_at.is_null(),
    )
    .await?;
    let Some(application) = application else {
        return Ok(Err(unavailable()));
    };
    let apps = Catalog::load().await?;
    let plan = apps.find(code).map(|app| apps.plan_for(app)).unwrap_or_default();
    if tenant.status != TenantStatus::Active || !billing::lapsed(tenant.id, &plan).await?.is_empty() {
        return Ok(Err(unavailable()));
    }
    if !application.manages_access {
        return Ok(Err(error(
            403,
            "not_enabled",
            "Organisasi ini belum mengizinkan aplikasi mengelola akses karyawan.",
        )));
    }

    Ok(Ok(tenant))
}

fn result(email: String, outcome: GrantOutcome) -> Value {
    match outcome {
        GrantOutcome::Invited => json!({ "email": email, "status": "invited" }),
        GrantOutcome::Active { sub } => json!({ "email": email, "status": "active", "sub": sub }),
        GrantOutcome::Refused(message) => json!({ "email": email, "status": "refused", "message": message }),
        GrantOutcome::Limited => json!({
            "email": email,
            "status": "limited",
            "message": "Batas harian organisasi ini sudah tercapai. Coba lagi besok.",
        }),
    }
}

pub(super) fn error(status: u16, code: &str, message: &str) -> Response {
    Json(json!({ "error": code, "message": message }))
        .with_status(status)
        .into_response()
}
