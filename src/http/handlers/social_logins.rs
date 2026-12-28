use laravel::auth::Auth;
use laravel::auth::social::Error;
use laravel::inertia::{self, props};
use laravel::prelude::*;
use laravel::validation::InvalidInput;

use crate::actions::social::{self as accounts, SignIn};
use crate::http::handlers::{social_registrations, two_factor_challenges};
use crate::models::{AuditEvent, User};
use crate::social::{self, Callback, Network};

pub async fn create(Params(network): Params<Network>, session: Session) -> laravel::Result<Response> {
    if !network.is_ready() && !laravel::config().app.env.is_production() {
        return Ok(inertia::render("auth/SocialSetup", props! { setup => network.setup() }).into_response());
    }

    Ok(social::redirect(network, &session)?.into_response())
}

/// The provider's answer: signs a visitor in, or adds the provider to whoever is signed in.
pub async fn show(
    Params(network): Params<Network>,
    session: Session,
    auth: Auth<User>,
    Query(callback): Query<Callback>,
) -> laravel::Result<Redirect> {
    let signed_in = auth.user().await?;
    let label = network.label();

    let identity = match social::identity(network, &session, &callback).await {
        Ok(identity) => identity,
        Err(error @ (Error::NotConfigured(_) | Error::UnknownProvider(_))) => return Err(error.into()),
        Err(error) => {
            let message = if matches!(error, Error::Denied) {
                format!("Login {label} dibatalkan.")
            } else {
                tracing::warn!(%error, provider = network.key(), "social login failed");
                format!("Login {label} gagal. Silakan coba lagi.")
            };

            return Ok(refuse(signed_in.is_some(), message));
        }
    };

    if let Some(user) = signed_in {
        return Ok(match accounts::link(&user, &identity).await? {
            Some(problem) => refuse(true, problem),
            None => Redirect::to("/account").with("status", format!("{label} terhubung.")),
        });
    }

    match accounts::sign_in(identity).await? {
        SignIn::Known(user) if user.is_suspended() => {
            AuditEvent::record(user.id, "login_failed", None).await?;

            Ok(refuse(false, "Akun ini sedang ditangguhkan.".to_owned()))
        }
        SignIn::Known(user) => two_factor_challenges::sign_in(&auth, &session, &user, true, None).await,
        SignIn::NeedsEmail(identity) => {
            session.put(social_registrations::PENDING, &identity);

            Ok(Redirect::to("/auth/complete"))
        }
        SignIn::Conflict => Ok(refuse(
            false,
            format!("Email ini sudah terhubung ke akun {label} lain. Masuk dengan cara yang biasa."),
        )),
    }
}

fn refuse(signed_in: bool, message: String) -> Redirect {
    let mut errors = InvalidInput::new();
    errors.add("social", message);

    Redirect::to(if signed_in { "/account" } else { "/login" }).with_errors(errors)
}
