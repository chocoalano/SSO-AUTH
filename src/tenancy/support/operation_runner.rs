//! Makes the call that an order is for, and keeps how it went. The platform asks a tenant's
//! application to do one named thing, once: an answer that does not come is not a reason to ask
//! again, because the thing may have been done.

use laravel::http::client::{self, reqwest};
use laravel::prelude::*;
use serde_json::{Value, json};

use super::alerts;
use super::operation_token::{self, Approval, Issued, OperationRequest, Refusal};
use crate::models::{OperationStatus, SupportOperation, Tenant, User};

const TIMEOUT_SECONDS: i64 = 20;
const NOT_KNOWN: &str = "Jawaban tidak dikenal sebagai jawaban HRMS atas perintah ini. Operasi mungkin sudah atau belum dijalankan: periksa jejak audit HRMS sebelum mengulang.";
const NO_ANSWER: &str = "Tidak ada jawaban dari aplikasi. Operasi mungkin sudah atau belum dijalankan: periksa jejak audit HRMS sebelum mengulang.";

/// Signs an order for `request` and carries it to the tenant's application. The row it leaves is the
/// record of how it went; a refusal to sign calls nothing and leaves no row.
pub async fn run(
    operator: &User,
    tenant: &Tenant,
    request: &OperationRequest,
) -> laravel::Result<Result<SupportOperation, Refusal>> {
    match operation_token::issue(operator, tenant, request).await? {
        Ok(issued) => Ok(Ok(carry(issued).await?)),
        Err(refusal) => Ok(Err(refusal)),
    }
}

/// The same with a second person's agreement in hand. Only the agreement's own request carries it out.
pub(super) async fn run_with(
    operator: &User,
    tenant: &Tenant,
    request: &OperationRequest,
    approval: Option<Approval>,
) -> laravel::Result<Result<SupportOperation, Refusal>> {
    match operation_token::issue_with(operator, tenant, request, approval).await? {
        Ok(issued) => Ok(Ok(carry(issued).await?)),
        Err(refusal) => Ok(Err(refusal)),
    }
}

/// Sends the order, and ends the row with what came back. The tenant and the address are those of
/// the row and of the one HRMS client, never anything a caller chose for this call.
async fn carry(issued: Issued) -> laravel::Result<SupportOperation> {
    let Issued { mut run, token } = issued;
    let tenant = Tenant::find_or_fail(run.tenant_id).await?;
    let Some(address) = operation_token::hrms_client()
        .await?
        .as_ref()
        .and_then(operation_token::address_of)
    else {
        run.finish(
            OperationStatus::Failed,
            None,
            Some("tanpa_alamat"),
            Some("Alamat aplikasi HRMS tidak ditemukan saat perintah dikirim."),
        )
        .await?;

        return Ok(run);
    };

    let answer = client::post(format!("{address}/api/v1/hrms/support/operations/{}", run.operation))
        .token(&token)
        .header("x-correlation-id", format!("sup-{}", run.id))
        .configure_transport(|transport| transport.redirect(reqwest::redirect::Policy::none()))
        .timeout(TIMEOUT_SECONDS.seconds())
        .json(json!({ "tenant": tenant.public_id, "params": run.params.0 }))
        .await;

    match answer {
        Ok(response) => {
            let status = response.status().as_u16();
            let body: Value = response.json().unwrap_or_default();
            let (outcome, code, message) = read(status, &body, &run.operation);
            run.finish(
                outcome,
                Some(i32::from(status)),
                Some(&code),
                Some(&without(&message, &token)),
            )
            .await?;
        }
        Err(error) => {
            laravel::report(error);
            run.finish(OperationStatus::Unknown, None, Some("tanpa_jawaban"), Some(NO_ANSWER))
                .await?;
        }
    }
    alerts::operation_finished(&run).await;

    Ok(run)
}

/// What an answer comes to: how the order ended, the application's word for it, and its words.
///
/// Only an answer in the shape of HRMS's own counts as what it says. A `200` with anything else, and
/// a `502`, `503` or `504` that HRMS did not write (a proxy giving up), leave open whether the thing
/// was done, so they are `Unknown` and nobody is told it was.
fn read(status: u16, body: &Value, operation: &str) -> (OperationStatus, String, String) {
    let said = |name: &str| body["error"][name].as_str().map(str::to_owned);
    let refusal = || {
        (
            said("code").unwrap_or_else(|| format!("http_{status}")),
            said("message").unwrap_or_else(|| "Jawaban tidak dikenal dari aplikasi.".to_owned()),
        )
    };
    let unknown = |code: &str| (OperationStatus::Unknown, code.to_owned(), NOT_KNOWN.to_owned());

    match status {
        200 => match (body["data"]["operation"].as_str(), body["data"]["summary"].as_str()) {
            (Some(named), Some(summary)) if named == operation => {
                (OperationStatus::Succeeded, "ok".to_owned(), summary.to_owned())
            }
            _ => unknown("jawaban_tak_dikenal"),
        },
        502..=504 if said("code").is_none() => unknown(&format!("http_{status}")),
        429 | 500..=599 => {
            let (code, message) = refusal();

            (OperationStatus::Failed, code, message)
        }
        400..=499 => {
            let (code, message) = refusal();

            (OperationStatus::Refused, code, message)
        }
        _ => (
            OperationStatus::Failed,
            "jawaban_tak_terduga".to_owned(),
            format!("Aplikasi menjawab dengan status {status}, yang bukan jawaban perintah ini."),
        ),
    }
}

/// An application that echoed what it was sent does not put the order into the record.
fn without(message: &str, token: &str) -> String {
    message.replace(token, "[token]")
}
