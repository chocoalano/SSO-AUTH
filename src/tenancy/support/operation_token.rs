//! The order that makes a tenant's application carry out a named operation: a token the platform
//! signs for five minutes and one use, and the row that records it. Everything is checked before
//! anything is signed or written, and the row is the only trace: no token is kept.

use laravel::db::Json;
use laravel::model::create;
use laravel::prelude::*;
use laravel::str;
use laravel::time::Timestamp;
use laravel::validation::{InvalidInput, invalid};
use serde_json::{Value, json};
use url::Url;

use super::operation_catalog::{self, OperationSpec};
use super::session;
use crate::actions::{oauth, oidc};
use crate::models::{
    ApplicationStatus, ApprovalStatus, OauthClient, OperationStatus, SupportOperation, SupportOperationApproval,
    SupportRole, Tenant, TenantApplication, TenantStatus, User,
};

/// The most a token may live, from the moment it is signed.
pub const LIFETIME_SECONDS: i64 = 300;
/// The code the catalog keeps the application under.
const APPLICATION: &str = "HRMS";
const LONGEST_TICKET: usize = 120;
const SHORTEST_REASON: usize = 20;
const LONGEST_REASON: usize = 1_000;

/// What someone asks for: the operation by name, why, and what it is to be done to.
#[derive(Clone, Debug)]
pub struct OperationRequest {
    pub operation: String,
    pub ticket: String,
    pub reason: String,
    pub params: Value,
}

/// A second person's agreement to one operation on one tenant with one set of parameters. It cannot
/// be made up: the only way to one is a request that someone agreed to and nobody used, and the order
/// that is signed on it asks the database again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Approval {
    id: u64,
    approver_id: u64,
    operation: String,
    tenant_id: u64,
    params_sha256: String,
    expires_at: Timestamp,
}

impl Approval {
    /// What the request holds, if it holds an agreement: someone other than its requester agreed to
    /// it, and it was not used.
    pub fn of(request: &SupportOperationApproval) -> Option<Self> {
        if request.status != ApprovalStatus::Approved || request.used_at.is_some() {
            return None;
        }

        Some(Self {
            id: request.id,
            approver_id: request.approver_id?,
            operation: request.operation.clone(),
            tenant_id: request.tenant_id,
            params_sha256: request.params_sha256.clone(),
            expires_at: request.expires_at,
        })
    }
}

/// Why an order was not signed, for a reason the person can act on. Whatever is wrong with what
/// they typed, or with who they are, is an error instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    NeedsApproval,
    ApproverIsRequester,
    ApproverNotAllowed,
    ApprovalMismatch,
    ApprovalAlreadyUsed,
    ApprovalExpired,
    ApprovalNotGranted,
    TenantNotReady,
    NoApplicationAddress,
}

impl Refusal {
    pub fn message(&self) -> &'static str {
        match self {
            Self::NeedsApproval => {
                "Operasi ini butuh persetujuan orang kedua. Ajukan permintaan persetujuan lebih dulu; operasi baru berjalan setelah disetujui."
            }
            Self::ApproverIsRequester => "Penyetuju harus orang lain, bukan pemohon.",
            Self::ApproverNotAllowed => {
                "Penyetuju harus berperan penyetuju atau admin dukungan, dengan autentikasi dua langkah aktif."
            }
            Self::ApprovalMismatch => "Persetujuan ini untuk tenant, operasi, atau parameter yang berbeda.",
            Self::ApprovalAlreadyUsed => "Persetujuan ini sudah dipakai untuk satu operasi.",
            Self::ApprovalExpired => "Persetujuan ini sudah kedaluwarsa. Ajukan ulang bila masih perlu.",
            Self::ApprovalNotGranted => "Persetujuan ini tidak ada, atau sudah tidak berlaku.",
            Self::TenantNotReady => {
                "Tenant belum siap: pastikan tenant aktif, databasenya sudah dibuat, dan HRMS aktif."
            }
            Self::NoApplicationAddress => {
                "Alamat aplikasi HRMS belum diatur atau tidak jelas: harus ada tepat satu klien HRMS yang aktif, berahasia, dan punya alamat peristiwa."
            }
        }
    }
}

/// The signed order, which goes to the application once, and the row that records it.
pub struct Issued {
    pub run: SupportOperation,
    pub token: String,
}

/// Signs an order for `request` that needs no agreement. One that does is refused here, whoever asks:
/// its order is signed only from a request that a second person agreed to, which is carried out by
/// [`operation_approvals::carry_out`](super::operation_approvals::carry_out) and by nothing else.
pub async fn issue(
    operator: &User,
    tenant: &Tenant,
    request: &OperationRequest,
) -> laravel::Result<Result<Issued, Refusal>> {
    let order = prepare(operator, request).await?;
    if order.spec.approval {
        return Ok(Err(Refusal::NeedsApproval));
    }

    issue_with(operator, tenant, request, None).await
}

/// The same with the agreement in hand, whose rules are all kept here: another person, of enough
/// standing, for this very order, in time and used once, and still what the request in the database
/// says it is. This is not where an agreement is found: only the request that a second person agreed
/// to gives one.
///
/// Public so that the tests can sign an order the way a process that dies half way does, and with an
/// agreement for another order than the one asked for. Nothing it is given can make an agreement:
/// [`Approval::of`] is the only way to one, and it is checked against the database again here.
pub async fn issue_with(
    operator: &User,
    tenant: &Tenant,
    request: &OperationRequest,
    approval: Option<Approval>,
) -> laravel::Result<Result<Issued, Refusal>> {
    let order = prepare(operator, request).await?;
    let tenant = Tenant::find_or_fail(tenant.id).await?;
    if !is_ready(&tenant).await? {
        return Ok(Err(Refusal::TenantNotReady));
    }
    let Some(client) = hrms_client().await? else {
        return Ok(Err(Refusal::NoApplicationAddress));
    };
    let approval = match agreement(&order, &tenant, approval).await? {
        Ok(approval) => approval,
        Err(refusal) => return Ok(Err(refusal)),
    };

    record_and_sign(&order, &tenant, &client, approval).await
}

/// The one HRMS client the platform calls: switched on, able to prove who it is, and listening.
/// Two of them is not a choice the platform makes for anyone.
pub async fn hrms_client() -> laravel::Result<Option<OauthClient>> {
    let clients = OauthClient::query()
        .filter(
            OauthClient::app_code.eq(APPLICATION)
                & OauthClient::disabled_at.is_null()
                & OauthClient::secret_hash.is_not_null()
                & OauthClient::events_uri.is_not_null(),
        )
        .get()
        .await?;
    let mut listening = clients.into_iter().filter(|client| address_of(client).is_some());

    Ok(match (listening.next(), listening.next()) {
        (Some(client), None) => Some(client),
        _ => None,
    })
}

/// Where an application is called: the address its events go to, without its path. Only a safe
/// address counts, the same kind the platform asks for when it is registered.
pub fn address_of(client: &OauthClient) -> Option<String> {
    let events = client.events_uri.as_deref()?;
    if !oauth::is_safe_redirect_uri(events) {
        return None;
    }
    let url = Url::parse(events).ok()?;
    if !url.username().is_empty() || url.password().is_some() {
        return None;
    }

    Some(url.origin().ascii_serialization())
}

/// What a request comes to once it has been read: who, which operation, and what to.
pub(super) struct Order {
    pub(super) operator: User,
    pub(super) spec: &'static OperationSpec,
    pub(super) ticket: String,
    pub(super) reason: String,
    pub(super) params: Value,
    pub(super) params_sha256: String,
}

/// The person as the database says they are now, and what they typed, or what is wrong with it.
pub(super) async fn prepare(operator: &User, request: &OperationRequest) -> laravel::Result<Order> {
    let operator = session::current_operator(operator.id).await?.or_abort(403)?;
    let (ticket, reason) = (request.ticket.trim(), request.reason.trim());
    if ticket.is_empty() || ticket.chars().count() > LONGEST_TICKET {
        invalid!(ticket => "Tulis nomor tiket, paling banyak 120 karakter.");
    }
    let reason_length = reason.chars().count();
    if !(SHORTEST_REASON..=LONGEST_REASON).contains(&reason_length) {
        invalid!(reason => "Tulis alasan, 20 sampai 1.000 karakter.");
    }
    let Some(spec) = operation_catalog::find(request.operation.trim()) else {
        invalid!(operation => "Operasi ini tidak dikenal.");
    };
    let params = match operation_catalog::validate(spec, &request.params) {
        Ok(params) => params,
        Err(complaints) => {
            let mut errors = InvalidInput::new();
            for (field, message) in complaints {
                let field = if field == "params" {
                    field
                } else {
                    format!("params.{field}")
                };
                errors.add(field, message);
            }

            return Err(errors.into());
        }
    };

    Ok(Order {
        operator,
        spec,
        ticket: ticket.to_owned(),
        reason: reason.to_owned(),
        params_sha256: operation_catalog::params_sha256(&params),
        params,
    })
}

pub(super) async fn is_ready(tenant: &Tenant) -> laravel::Result<bool> {
    if tenant.status != TenantStatus::Active || tenant.database_name.is_none() {
        return Ok(false);
    }

    TenantApplication::query()
        .filter(
            TenantApplication::tenant_id.eq(tenant.id)
                & TenantApplication::app_code.eq(APPLICATION)
                & TenantApplication::status.eq(ApplicationStatus::Active)
                & TenantApplication::disabled_at.is_null(),
        )
        .exists()
        .await
}

/// The agreement to write on the row, when the operation needs one and it is good.
async fn agreement(
    order: &Order,
    tenant: &Tenant,
    approval: Option<Approval>,
) -> laravel::Result<Result<Option<Approval>, Refusal>> {
    if !order.spec.approval {
        return Ok(Ok(None));
    }
    let Some(approval) = approval else {
        return Ok(Err(Refusal::NeedsApproval));
    };
    if approval.approver_id == order.operator.id {
        return Ok(Err(Refusal::ApproverIsRequester));
    }
    let approver = session::current_operator(approval.approver_id).await?;
    if !approver.is_some_and(|approver| {
        approver
            .support_role
            .is_some_and(|role| role.at_least(SupportRole::Approver))
    }) {
        return Ok(Err(Refusal::ApproverNotAllowed));
    }
    if approval.operation != order.spec.name
        || approval.tenant_id != tenant.id
        || approval.params_sha256 != order.params_sha256
    {
        return Ok(Err(Refusal::ApprovalMismatch));
    }
    if is_used(approval.id).await? {
        return Ok(Err(Refusal::ApprovalAlreadyUsed));
    }
    if approval.expires_at <= laravel::now().timestamp() {
        return Ok(Err(Refusal::ApprovalExpired));
    }
    // A value can be made of a row that was never saved, or that has changed since; the clock can
    // run back. What the database holds now is what counts.
    let held = SupportOperationApproval::find(approval.id).await?;
    if held.as_ref().and_then(Approval::of).as_ref() != Some(&approval) {
        return Ok(Err(Refusal::ApprovalNotGranted));
    }

    Ok(Ok(Some(approval)))
}

async fn is_used(approval_id: u64) -> laravel::Result<bool> {
    SupportOperation::query()
        .filter(SupportOperation::approval_id.eq(approval_id))
        .exists()
        .await
}

/// Writes the row, then signs what the row says. A row that could not be signed is ended as
/// failed, not left issued for a token nobody has.
async fn record_and_sign(
    order: &Order,
    tenant: &Tenant,
    client: &OauthClient,
    approval: Option<Approval>,
) -> laravel::Result<Result<Issued, Refusal>> {
    let issued_at = laravel::now();
    let expires_at = issued_at.plus(LIFETIME_SECONDS.seconds()).timestamp();
    let approval_id = approval.as_ref().map(|approval| approval.id);
    // Read before anything is written, so that a failure here burns no agreement.
    let approver = match &approval {
        Some(approval) => Some(User::find_or_fail(approval.approver_id).await?.public_id.to_string()),
        None => None,
    };

    let created = create!(SupportOperation {
        tenant_id: tenant.id,
        operator_id: order.operator.id,
        operation: order.spec.name,
        params: Json(order.params.clone()),
        params_sha256: order.params_sha256.clone(),
        ticket: order.ticket.clone(),
        reason: order.reason.clone(),
        risk: order.spec.risk,
        approval_id: approval_id,
        approver_id: approval.as_ref().map(|approval| approval.approver_id),
        jti: str::random(32),
        expires_at: expires_at,
        status: OperationStatus::Issued,
    })
    .await;
    let mut run = match created {
        Ok(run) => run,
        // Two orders raced for one agreement: the table let only one of them in.
        Err(error) => match approval_id {
            Some(id) if is_used(id).await? => return Ok(Err(Refusal::ApprovalAlreadyUsed)),
            _ => return Err(error),
        },
    };

    let claims = json!({
        "iss": oidc::issuer(),
        "aud": client.client_id,
        "sub": order.operator.public_id,
        "name": order.operator.name,
        "tenant": tenant.public_id,
        "operation": order.spec.name,
        "ticket": order.ticket,
        "reason": order.reason,
        "params_sha256": order.params_sha256,
        "approval": approval_id,
        "approver": approver,
        "run": run.id,
        "jti": run.jti,
        "iat": issued_at.timestamp().as_second(),
        "exp": expires_at.as_second(),
    });

    match oidc::sign("support+jwt", &claims).await {
        Ok(token) => Ok(Ok(Issued { run, token })),
        Err(error) => {
            run.finish(
                OperationStatus::Failed,
                None,
                Some("tanpa_tanda_tangan"),
                Some("Token tidak dapat ditandatangani."),
            )
            .await?;

            Err(error)
        }
    }
}
