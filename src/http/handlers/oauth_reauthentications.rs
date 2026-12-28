use laravel::auth::Auth;
use laravel::inertia;
use laravel::prelude::*;

use crate::models::User;

#[laravel::input]
#[validate(authenticated)]
pub struct Reauthentication {
    continue_to: String,
}

/// Signs the person out of ESAS only, so signing in again carries them back to the application's
/// request. A button rather than a link, so another site can't sign anyone out.
pub async fn store(
    auth: Auth<User>,
    session: Session,
    Valid(form): Valid<Reauthentication>,
) -> laravel::Result<Redirect> {
    auth.logout().await?;
    inertia::clear_history()?;

    if let Some(query) = form.continue_to.strip_prefix("/oauth/authorize?") {
        // Asked once; keeping these would ask again after signing in, for ever.
        let query = query
            .split('&')
            .filter(|pair| !pair.starts_with("prompt=") && !pair.starts_with("max_age="))
            .collect::<Vec<_>>()
            .join("&");
        // Where `Redirect::intended` looks.
        session.put("url.intended", format!("/oauth/authorize?{query}"));
    }

    Ok(Redirect::to("/login"))
}
