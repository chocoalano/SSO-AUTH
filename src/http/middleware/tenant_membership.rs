use laravel::http::{Next, middleware};
use laravel::prelude::*;

use crate::models::{Tenant, TenantPolicy, User};

/// Runs before validation, so an outsider gets the same 404 from every tenant URL.
#[middleware]
pub async fn ensure_tenant_member(
    Authenticated(user): Authenticated<User>,
    request: Request,
    next: Next,
) -> laravel::Result<Response> {
    let tenant: Tenant = request.model("tenant").await?;
    user.authorize(TenantPolicy::view, &tenant).await?;

    Ok(next.run(request).await)
}
