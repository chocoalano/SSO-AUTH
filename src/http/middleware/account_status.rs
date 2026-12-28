use laravel::auth::Auth;
use laravel::http::{Next, middleware};
use laravel::prelude::*;

use crate::models::User;

#[middleware]
pub async fn ensure_account_is_active(auth: Auth<User>, request: Request, next: Next) -> laravel::Result<Response> {
    if auth.user().await?.is_some_and(|user| user.is_suspended()) {
        auth.logout().await?;

        return Ok(Redirect::to("/login").into_response());
    }

    Ok(next.run(request).await)
}
