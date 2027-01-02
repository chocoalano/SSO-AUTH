use laravel::http::{Next, middleware};
use laravel::prelude::*;

use crate::models::{SupportRole, User};

/// Lets through someone on the support team who is at least `minimum` and has the second step on.
/// Everyone else gets the answer for a page that isn't there.
#[middleware]
pub async fn ensure_support_role(
    Authenticated(user): Authenticated<User>,
    request: Request,
    next: Next,
    minimum: SupportRole,
) -> laravel::Result<Response> {
    let Some(role) = user.support_role else {
        return Err(laravel::abort(404));
    };
    if !user.has_two_factor() {
        return Ok(Redirect::to("/account")
            .with(
                "status",
                "Aktifkan verifikasi dua langkah untuk membuka akses dukungan.",
            )
            .into_response());
    }
    laravel::abort_unless(role.at_least(minimum), 403)?;

    Ok(next.run(request).await)
}
