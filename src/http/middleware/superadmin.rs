use laravel::http::{Next, middleware};
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::actions::{oidc, two_factor};
use crate::models::User;

/// The session entry holding who last proved themselves for a change, and when.
const CONFIRMED: &str = "superadmin_confirmed";
const FRESH_SECONDS: i64 = 15 * 60;

pub const CODE_NEEDED: &str = "Masukkan kode 6 angka terbaru dari aplikasi authenticator Anda.";

#[laravel::input]
struct Proof {
    code: Option<String>,
}

/// Whether the person entered an authenticator code recently enough to change things.
pub fn has_fresh_proof(session: &Session, user: &User) -> bool {
    let since = laravel::now().timestamp().as_second() - FRESH_SECONDS;
    let signed_in: Option<i64> = session.get(oidc::AUTH_TIME);
    let confirmed: Option<(u64, i64)> = session.get(CONFIRMED);

    signed_in.is_some_and(|at| at > since) || confirmed.is_some_and(|(id, at)| id == user.id && at > since)
}

/// Everyone else gets the answer they would get for a page that isn't there.
#[middleware]
pub async fn ensure_superadmin(
    Authenticated(user): Authenticated<User>,
    request: Request,
    next: Next,
) -> laravel::Result<Response> {
    if !user.is_superadmin() {
        return Err(laravel::abort(404));
    }
    if !user.has_two_factor() {
        return Ok(Redirect::to("/account")
            .with(
                "status",
                "Aktifkan verifikasi dua langkah untuk membuka panel superadmin.",
            )
            .into_response());
    }

    Ok(next.run(request).await)
}

/// A change needs an authenticator code from the last quarter hour, so a session left open or
/// stolen can look but not touch.
#[middleware]
pub async fn confirm_superadmin_changes(
    Authenticated(user): Authenticated<User>,
    mut request: Request,
    next: Next,
) -> laravel::Result<Response> {
    if matches!(request.method().as_str(), "GET" | "HEAD") {
        return Ok(next.run(request).await);
    }

    let fresh = has_fresh_proof(request.session()?, &user);
    if !fresh {
        request.load_input().await?;
        let proof: Proof = request.parse()?;
        let ip = request.ip().to_string();
        let accepted = match proof.code {
            Some(code) => two_factor::check(&user, &code, Some(ip)).await?.is_some(),
            None => false,
        };

        if !accepted {
            invalid!(code => CODE_NEEDED);
        }
        request
            .session()?
            .put(CONFIRMED, (user.id, laravel::now().timestamp().as_second()));
    }

    Ok(next.run(request).await)
}
