//! The requester's last confirmation: the agreed request is carried out, as it was agreed to.

use laravel::prelude::*;
use laravel::validation::invalid;

use crate::http::handlers::superadmin::support_operation_approvals::{address, said};
use crate::http::handlers::superadmin::support_operations::outcome_words;
use crate::models::{AuditEvent, SupportOperationApproval, Tenant, User};
use crate::tenancy::support::operation_approvals;

#[laravel::input]
#[validate(authenticated)]
pub struct Run {
    pub reason: Option<String>,
}

pub async fn store(
    Authenticated(operator): Authenticated<User>,
    support_operation_approval: SupportOperationApproval,
    Valid(input): Valid<Run>,
) -> laravel::Result<Redirect> {
    let request = support_operation_approval;
    laravel::abort_unless(request.requester_id == operator.id, 404)?;

    let run = match operation_approvals::carry_out(request.id, &operator).await? {
        Ok(run) => run,
        Err(refusal) => invalid!(run => refusal.message()),
    };
    let tenant = Tenant::find_or_fail(request.tenant_id).await?;
    AuditEvent::record_admin(
        &operator,
        Some(&tenant),
        "admin_support_operation_run",
        format!("{} ({})", run.operation, run.ticket),
        &format!(
            "Hasil: {}, persetujuan #{}{}",
            run.status.name(),
            request.id,
            said(input.reason.as_deref())
        ),
    )
    .await?;

    Ok(Redirect::to(address(&request)).with("status", outcome_words(&run)))
}
