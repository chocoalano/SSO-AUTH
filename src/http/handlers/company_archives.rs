use laravel::model::update;
use laravel::prelude::*;

use crate::actions::tenants;
use crate::http::handlers::companies::CompanyParam;
use crate::models::{AuditEvent, Company, Tenant, TenantPolicy, User};
use crate::tenancy;

pub async fn store(
    Authenticated(user): Authenticated<User>,
    tenant: Tenant,
    Params(params): Params<CompanyParam>,
) -> laravel::Result<Redirect> {
    user.authorize(TenantPolicy::manage, &tenant).await?;
    tenants::ensure_ready(&tenant)?;

    let code = tenancy::on_core(&tenant, async || {
        let mut company = Company::find_or_fail(params.company).await?;
        update!(company {
            archived_at: laravel::now()
        })
        .await?;

        Ok(company.code)
    })
    .await?;
    AuditEvent::record_change(&user, &tenant, "company_archived", code).await?;

    Ok(Redirect::back().with("status", "Perusahaan diarsipkan."))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    tenant: Tenant,
    Params(params): Params<CompanyParam>,
) -> laravel::Result<Redirect> {
    user.authorize(TenantPolicy::manage, &tenant).await?;
    tenants::ensure_ready(&tenant)?;

    let code = tenancy::on_core(&tenant, async || {
        let mut company = Company::find_or_fail(params.company).await?;
        update!(company { archived_at: None }).await?;

        Ok(company.code)
    })
    .await?;
    AuditEvent::record_change(&user, &tenant, "company_restored", code).await?;

    Ok(Redirect::back().with("status", "Perusahaan dipulihkan."))
}
