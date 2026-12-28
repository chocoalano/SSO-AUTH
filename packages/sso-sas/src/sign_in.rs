use laravel::auth::Auth;
use laravel::auth::social::{self, Driver, Profile, Tokens};
use laravel::config::{Config, Section};
use laravel::http::Redirect;
use laravel::prelude::*;
use serde_json::Value;

use crate::state::{Fresh, Grant, Link};
use crate::{Account, Audience, Identity, SsoConfig, Tenant};

/// The platform's endpoints, registered with Laravel's social login once for each client.
pub(crate) struct Platform {
    pub url: String,
}

impl Driver for Platform {
    fn authorize_url(&self) -> String {
        format!("{}/oauth/authorize", self.url)
    }

    fn token_url(&self) -> String {
        format!("{}/api/oauth/token", self.url)
    }

    fn scopes(&self) -> &[&str] {
        &["openid", "profile", "email"]
    }

    async fn user(&self, tokens: &Tokens<'_>) -> Result<Profile, social::Error> {
        tokens.user_info(format!("{}/api/oauth/userinfo", self.url)).await
    }
}

impl Platform {
    pub(crate) fn of(config: &Config) -> Self {
        Self {
            url: config.section::<SsoConfig>().base().to_owned(),
        }
    }
}

// Each door has handlers of its own: `Redirect::intended` finds a route by its handler, and a
// handler on two routes names neither.

/// `GET /auth/sso-sas/redirect`: sends the person to the platform to sign in for their company.
pub async fn redirect() -> laravel::Result<Redirect> {
    social::redirect(Audience::Company.provider())
}

/// `GET /auth/sso-candidate/redirect`: sends the person to the platform to sign in as a candidate.
pub async fn candidate_redirect() -> laravel::Result<Redirect> {
    social::redirect(Audience::Candidate.provider())
}

/// `GET /auth/sso-sas/callback`: where the platform sends them back.
pub async fn callback<U: Account>(
    auth: Auth<U>,
    session: Session,
    config: Section<SsoConfig>,
) -> laravel::Result<Redirect> {
    come_back(Audience::Company, auth, &session, &config).await
}

/// `GET /auth/sso-candidate/callback`: where the platform sends candidates back.
pub async fn candidate_callback<U: Account>(
    auth: Auth<U>,
    session: Session,
    config: Section<SsoConfig>,
) -> laravel::Result<Redirect> {
    come_back(Audience::Candidate, auth, &session, &config).await
}

/// `GET /auth/sso-sas/home`: where a person lands after signing in, when no page was waiting.
pub async fn home(config: Section<SsoConfig>) -> Redirect {
    Redirect::to(config.home.clone())
}

/// `GET /auth/sso-candidate/home`: where a candidate lands after signing in, when no page was waiting.
pub async fn candidate_home(config: Section<SsoConfig>) -> laravel::Result<Redirect> {
    Ok(Redirect::to(config.door(Audience::Candidate)?.home.to_owned()))
}

/// `POST /auth/sso-sas/logout`: signs out here, then at the platform, which brings them back.
pub async fn logout<U: Account>(
    auth: Auth<U>,
    session: Session,
    config: Section<SsoConfig>,
) -> laravel::Result<Redirect> {
    sign_out(Audience::Company, auth, &session, &config).await
}

/// `POST /auth/sso-candidate/logout`: the same for a candidate.
pub async fn candidate_logout<U: Account>(
    auth: Auth<U>,
    session: Session,
    config: Section<SsoConfig>,
) -> laravel::Result<Redirect> {
    sign_out(Audience::Candidate, auth, &session, &config).await
}

/// Signs in the person the platform sent back through this audience's client. It replaces whatever
/// this browser session signed in as before, through either client.
async fn come_back<U: Account>(
    audience: Audience,
    auth: Auth<U>,
    session: &Session,
    config: &SsoConfig,
) -> laravel::Result<Redirect> {
    let client = config.door(audience)?;
    let profile = match social::user(audience.provider()).await {
        Ok(profile) => profile,
        Err(social::Error::Denied) => return Ok(refused(session, client.logout_redirect, "access_denied")),
        Err(error) => return Err(error.into()),
    };
    let previous = Link::of(session);

    let identity = identity_of(&profile, audience);
    let user = U::sync(&identity).await?;
    auth.login(&user).await?;

    let now = laravel::now().timestamp().as_second();
    let grant = laravel::str::random(40);
    let fresh = Fresh {
        access: &profile.token.access,
        refresh: profile.token.refresh.as_deref(),
        expires_at: profile.token.expires_at.map(|at| at.as_second()),
    };
    Grant::new(identity.sub.clone(), fresh, identity.tenants, now)?
        .save(&grant)
        .await?;
    Link {
        grant,
        sub: identity.sub,
        audience,
        signed_in_at: now,
    }
    .put(session);
    // One session, one mode. Through the same door the old grant is left to expire, as it always was.
    if let Some(previous) = previous.filter(|previous| previous.audience != audience) {
        Grant::drop(&previous.grant).await?;
    }

    Ok(match audience {
        Audience::Company => Redirect::intended(home, ()),
        Audience::Candidate => Redirect::intended(candidate_home, ()),
    })
}

/// Signs out here, then at the platform through the client the session signed in with, whichever
/// door's logout was used: the platform brings people back only to an address registered for it.
async fn sign_out<U: Account>(
    door: Audience,
    auth: Auth<U>,
    session: &Session,
    config: &SsoConfig,
) -> laravel::Result<Redirect> {
    let fallback = config.door(door)?;
    let link = Link::of(session);
    if let Some(link) = &link {
        Grant::drop(&link.grant).await?;
    }
    auth.logout().await?;
    session.invalidate()?;

    let client = link.and_then(|link| config.client(link.audience)).unwrap_or(fallback);
    let mut url = url::Url::parse(&format!("{}/oauth/logout", config.base()))
        .map_err(|error| laravel::abort_with(500, error.to_string()))?;
    url.query_pairs_mut()
        .append_pair("client_id", client.id)
        .append_pair("post_logout_redirect_uri", &laravel::url::to(client.logout_redirect));

    Ok(Redirect::to(url))
}

/// A sign-in the platform refused: back to a page that does not ask for one, with the reason.
fn refused(session: &Session, page: &str, reason: &str) -> Redirect {
    session.flash("sso_sas.error", reason);

    Redirect::to(page.to_owned())
}

fn identity_of(profile: &social::User, audience: Audience) -> Identity {
    Identity {
        sub: profile.id.clone(),
        name: profile.name.clone(),
        email: profile.email.as_ref().map(|email| email.address.clone()),
        email_verified: profile.email.as_ref().is_some_and(|email| email.verified),
        tenants: tenants_in(&profile.raw, audience),
    }
}

/// The tenants in a userinfo answer. Only an application tied to the catalogue is sent any, and a
/// candidate's session takes none even then, so a client tied to it by mistake gives no company
/// rights.
pub(crate) fn tenants_in(claims: &Value, audience: Audience) -> Vec<Tenant> {
    match audience {
        Audience::Company => serde_json::from_value(claims["tenants"].clone()).unwrap_or_default(),
        Audience::Candidate => Vec::new(),
    }
}
