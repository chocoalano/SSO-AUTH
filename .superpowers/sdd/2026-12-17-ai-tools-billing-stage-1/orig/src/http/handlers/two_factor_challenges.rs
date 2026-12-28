use laravel::auth::Auth;
use laravel::inertia::{self, props};
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};
use serde::{Deserialize, Serialize};

use crate::actions::{oidc, two_factor};
use crate::http::handlers::tenants;
use crate::models::{AuditEvent, User};

const PENDING: &str = "two_factor_pending";

/// Someone who got the password right and still owes a code.
#[derive(Serialize, Deserialize)]
struct Pending {
    user_id: u64,
    remember: bool,
    expires_at: i64,
}

#[laravel::input]
#[validate(anyone)]
pub struct Answer {
    #[validate(required.message("Masukkan kode."))]
    code: String,
}

/// Where every sign-in by password or provider ends: an account with two-factor stays a guest until
/// the code is right.
pub async fn sign_in(
    auth: &Auth<User>,
    session: &Session,
    user: &User,
    remember: bool,
    ip: Option<String>,
) -> laravel::Result<Redirect> {
    if user.has_two_factor() {
        let expires_at = laravel::now().plus(10.minutes()).timestamp().as_second();
        session.put(
            PENDING,
            &Pending {
                user_id: user.id,
                remember,
                expires_at,
            },
        );

        return Ok(Redirect::to("/login/code"));
    }

    session.forget(PENDING);
    complete(auth, session, user, remember, ip).await
}

pub async fn create(session: Session) -> laravel::Result<Response> {
    if waiting(&session).await?.is_none() {
        return Ok(Redirect::to("/login").into_response());
    }

    Ok(inertia::render("auth/TwoFactorChallenge", props! {}).into_response())
}

pub async fn store(auth: Auth<User>, session: Session, form: ValidRequest<Answer>) -> laravel::Result<Redirect> {
    let Some((pending, user)) = waiting(&session).await? else {
        return Ok(Redirect::to("/login"));
    };
    let ip = form.request().ip().to_string();

    if two_factor::check(&user, &form.code, Some(ip.clone())).await?.is_none() {
        invalid!(code => "Kode salah atau sudah dipakai.");
    }

    session.forget(PENDING);
    complete(&auth, &session, &user, pending.remember, Some(ip)).await
}

async fn waiting(session: &Session) -> laravel::Result<Option<(Pending, User)>> {
    let now = laravel::now().timestamp().as_second();
    let Some(pending) = session
        .get::<Pending>(PENDING)
        .filter(|pending| pending.expires_at > now)
    else {
        return Ok(None);
    };
    let user = User::find(pending.user_id)
        .await?
        .filter(|user| !user.is_suspended() && user.has_two_factor());

    Ok(user.map(|user| (pending, user)))
}

pub async fn complete(
    auth: &Auth<User>,
    session: &Session,
    user: &User,
    remember: bool,
    ip: Option<String>,
) -> laravel::Result<Redirect> {
    auth.login(user).remember(remember).await?;
    session.put(oidc::AUTH_TIME, laravel::now().timestamp().as_second());
    AuditEvent::record(user.id, "login", ip).await?;

    Ok(Redirect::intended(tenants::index, ()))
}
