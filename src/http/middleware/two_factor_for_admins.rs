use laravel::http::{Next, middleware};
use laravel::prelude::*;

use crate::actions::two_factor;
use crate::models::{Tenant, User};

/// Sends an owner or admin who still owes two-factor to the page that sets it up.
#[middleware]
pub async fn ensure_admins_have_two_factor(
    Authenticated(user): Authenticated<User>,
    request: Request,
    next: Next,
) -> laravel::Result<Response> {
    let tenant: Tenant = request.model("tenant").await?;
    let role = tenant.role_of(&user).await?;

    if two_factor::is_required(&user) && role.is_some_and(|role| role.manages()) {
        return Ok(Redirect::to("/account").into_response());
    }

    Ok(next.run(request).await)
}
