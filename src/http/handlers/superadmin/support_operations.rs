//! Named operations the support team orders a tenant's application to carry out. A person sees the
//! ones they ran, and an administrator of the team sees them all; to everyone else they are as good
//! as missing. Nothing here holds the order that was signed: only how it went.

use std::collections::BTreeMap;

use laravel::prelude::*;
use laravel::validation::invalid;
use serde_json::{Map, Value, json};

use crate::models::{AuditEvent, OperationStatus, SupportOperation, SupportRole, Tenant, User};
use crate::tenancy::support::operation_catalog::{self, ParamKind};
use crate::tenancy::support::operation_runner;
use crate::tenancy::support::operation_token::OperationRequest;

const HISTORY: u64 = 20;

#[laravel::input]
#[validate(authenticated)]
pub struct RunOperation {
    #[validate(required.message("Pilih operasi."))]
    pub operation: String,
    #[validate(
        required.message("Tulis nomor tiket."),
        max_length(120).message("Nomor tiket paling banyak :max karakter.")
    )]
    pub ticket: String,
    #[validate(required.message("Tulis alasannya."))]
    pub reason: String,
    /// What the operation is done to. The catalog says which fields there are and what shape each has.
    pub params: Option<BTreeMap<String, String>>,
}

impl RunOperation {
    /// What is asked, as an order or a request for an agreement reads it.
    pub fn into_request(self) -> OperationRequest {
        let params: Map<String, Value> = self
            .params
            .unwrap_or_default()
            .into_iter()
            .map(|(name, value)| (name, Value::String(value)))
            .collect();

        OperationRequest {
            operation: self.operation,
            ticket: self.ticket,
            reason: self.reason,
            params: Value::Object(params),
        }
    }
}

/// Orders the operation and goes back to the tenant's page with how it went. A refusal before
/// anything was signed is a message on the form.
pub async fn store(
    Authenticated(operator): Authenticated<User>,
    tenant: Tenant,
    Valid(input): Valid<RunOperation>,
) -> laravel::Result<Redirect> {
    let request = input.into_request();

    let run = match operation_runner::run(&operator, &tenant, &request).await? {
        Ok(run) => run,
        Err(refusal) => invalid!(operation => refusal.message()),
    };
    AuditEvent::record_admin(
        &operator,
        Some(&tenant),
        "admin_support_operation_run",
        format!("{} ({})", run.operation, run.ticket),
        &format!("Hasil: {}", run.status.name()),
    )
    .await?;

    Ok(Redirect::to(format!("/superadmin/tenants/{}?tab=support", tenant.slug)).with("status", outcome_words(&run)))
}

/// One run, for whoever ran it and for the team's administrators.
pub async fn show(
    Authenticated(viewer): Authenticated<User>,
    support_operation: SupportOperation,
) -> laravel::Result<Json<Value>> {
    let may = support_operation.operator_id == viewer.id || viewer.support_role == Some(SupportRole::Admin);
    laravel::abort_unless(may, 404)?;

    Ok(Json(row(
        &support_operation,
        &operator_names(&[&support_operation]).await?,
    )))
}

/// What the tenant's page lists for the support team: the catalog, and this tenant's last runs.
/// Anyone else gets neither.
pub async fn props(viewer: &User, tenant: &Tenant) -> laravel::Result<(Vec<Value>, Vec<Value>)> {
    if !viewer.is_support() {
        return Ok((Vec::new(), Vec::new()));
    }
    let runs = SupportOperation::query()
        .filter(SupportOperation::tenant_id.eq(tenant.id))
        .order_by(SupportOperation::id.desc())
        .limit(HISTORY)
        .get()
        .await?;
    let names = operator_names(&runs.iter().collect::<Vec<_>>()).await?;

    Ok((
        operation_catalog::catalog().iter().map(catalog_entry).collect(),
        runs.iter().map(|run| row(run, &names)).collect(),
    ))
}

fn catalog_entry(spec: &operation_catalog::OperationSpec) -> Value {
    json!({
        "name": spec.name,
        "label": spec.label,
        "risk": spec.risk,
        "approval": spec.approval,
        "params": spec.params.iter().map(|param| match param.kind {
            ParamKind::OneOf(choices) => json!({ "name": param.name, "label": param.label, "kind": "choice", "choices": choices }),
            ParamKind::EmployeeNumber | ParamKind::Slug => json!({ "name": param.name, "label": param.label, "kind": "text" }),
        }).collect::<Vec<_>>(),
    })
}

async fn operator_names(runs: &[&SupportOperation]) -> laravel::Result<BTreeMap<u64, String>> {
    let mut ids: Vec<u64> = runs.iter().map(|run| run.operator_id).collect();
    ids.sort_unstable();
    ids.dedup();
    let mut names = BTreeMap::new();
    for id in ids {
        if let Some(user) = User::find(id).await? {
            names.insert(id, user.name);
        }
    }

    Ok(names)
}

/// A run as the page shows it: how it went, never what was signed.
fn row(run: &SupportOperation, names: &BTreeMap<u64, String>) -> Value {
    let label = operation_catalog::find(&run.operation).map_or(run.operation.as_str(), |spec| spec.label);

    json!({
        "id": run.id,
        "operation": run.operation,
        "label": label,
        "operator": names.get(&run.operator_id),
        "ticket": run.ticket,
        "reason": run.reason,
        "params": run.params.0,
        "risk": run.risk,
        "approved": run.approval_id.is_some(),
        "status": run.status,
        "httpStatus": run.http_status,
        "code": run.outcome_code,
        "message": run.outcome_message,
        "createdAt": run.created_at,
        "finishedAt": run.finished_at,
    })
}

pub fn outcome_words(run: &SupportOperation) -> String {
    let code = run.outcome_code.as_deref().unwrap_or_default();
    let message = run.outcome_message.as_deref().unwrap_or_default();

    match run.status {
        OperationStatus::Succeeded => format!("Operasi dijalankan. {message}"),
        OperationStatus::Refused => format!("Operasi ditolak aplikasi ({code}). {message}"),
        OperationStatus::Failed => format!("Operasi gagal ({code}). {message}"),
        OperationStatus::Unknown => format!("Hasil belum jelas. {message}"),
        OperationStatus::Issued => "Perintah sudah ditandatangani, jawaban belum ada.".to_owned(),
    }
}
