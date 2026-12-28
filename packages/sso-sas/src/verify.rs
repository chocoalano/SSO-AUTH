use std::marker::PhantomData;

use laravel::axum::extract::FromRequestParts;
use laravel::axum::http::request::Parts;
use laravel::cache;
use laravel::http::client;
use laravel::http::{Middleware, Next, Redirect, Request, Response};
use laravel::prelude::*;
use laravel::session::Session;
use laravel::time::ToSpan;
use serde_json::Value;

use crate::sign_in::tenants_in;
use crate::state::{self, Fresh, Grant, Link};
use crate::{Account, Audience, Identity, SsoConfig, Tenant};

/// Middleware for the routes of signed-in people. It asks the platform again how they stand at
/// most once a minute, renews their tokens when they run out, and ends the session of anyone the
/// platform no longer lets in.
///
/// ```ignore
/// route.middleware((Authenticate, Verify::<User>::new())).group(|route| { /* ... */ });
/// ```
pub struct Verify<U>(PhantomData<fn() -> U>);

impl<U> Verify<U> {
    pub const fn new() -> Self {
        Self(PhantomData)
    }
}

impl<U> Default for Verify<U> {
    fn default() -> Self {
        Self::new()
    }
}

impl<U: Account> Middleware for Verify<U> {
    async fn handle(&self, mut request: Request, next: Next) -> laravel::Result<Response> {
        let session = request.session()?.clone();
        let Some(link) = Link::of(&session) else {
            return Ok(next.run(request).await);
        };
        let config = laravel::config::config();
        let config = config.section::<SsoConfig>();

        match standing::<U>(config, &link).await? {
            Some(grant) => {
                request.extensions_mut().insert(Sso {
                    sub: link.sub,
                    audience: link.audience,
                    signed_in_at: link.signed_in_at,
                    tenants: grant.tenants,
                });

                Ok(next.run(request).await)
            }
            None => {
                Grant::drop(&link.grant).await?;
                Link::forget(&session);
                session.invalidate()?;

                // A page asked for by script cannot follow a redirect to another site.
                laravel::abort_if(request.wants_json(), 401)?;

                let again = format!("/auth/{}/redirect", link.audience.provider());

                Ok(Redirect::to(laravel::url::to(&again)).into_response())
            }
        }
    }
}

/// What the platform says about the signed-in person: who they are, which client they signed in
/// through, and the tenants that let them into this application. Take it as a handler argument on
/// routes that use [`Verify`].
#[derive(Debug, Clone)]
pub struct Sso {
    sub: String,
    audience: Audience,
    signed_in_at: i64,
    tenants: Vec<Tenant>,
}

impl Sso {
    /// The platform's id for the person, which never changes.
    pub fn sub(&self) -> &str {
        &self.sub
    }

    /// The client this session signed in through. A candidate's has no tenants.
    pub fn audience(&self) -> Audience {
        self.audience
    }

    /// When this session signed in, in Unix seconds. Every new sign-in changes it, so what was kept
    /// in the session for an earlier one can be told apart.
    pub fn signed_in_at(&self) -> i64 {
        self.signed_in_at
    }

    pub fn tenants(&self) -> &[Tenant] {
        &self.tenants
    }

    pub fn tenant(&self, id: &str) -> Option<&Tenant> {
        self.tenants.iter().find(|tenant| tenant.id == id)
    }

    /// Whether the person may open this application in the tenant.
    pub fn is_member(&self, tenant: &str) -> bool {
        self.tenant(tenant).is_some()
    }

    /// Whether the person administers this application in the tenant.
    pub fn is_admin(&self, tenant: &str) -> bool {
        self.tenant(tenant).is_some_and(Tenant::is_admin)
    }

    pub fn can(&self, tenant: &str, permission: &str) -> bool {
        self.tenant(tenant).is_some_and(|tenant| tenant.can(permission))
    }
}

impl<S: Send + Sync> FromRequestParts<S> for Sso {
    type Rejection = laravel::Error;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        parts.extensions.get::<Self>().cloned().ok_or_else(|| {
            laravel::abort_with(
                500,
                "`Sso` needs the `sso_sas::Verify` middleware on the route, after `Authenticate`",
            )
        })
    }
}

/// The access token of the person using this browser session, renewed first if it is about to run
/// out, for calling the platform on their behalf. `None` when they have to sign in again. It is a
/// credential: keep it on the server, never in a page or a queued job.
pub async fn access_token(session: &Session) -> laravel::Result<Option<String>> {
    let Some(link) = Link::of(session) else {
        return Ok(None);
    };
    let config = laravel::config::config();
    let config = config.section::<SsoConfig>();

    cache::lock(&format!("sso_sas:ask:{}", link.grant), 20_i64.seconds())?
        .block(10_i64.seconds())
        .get(async || {
            let Some(mut grant) = Grant::load(&link.grant).await? else {
                return Ok(None);
            };
            let soon = laravel::now().timestamp().as_second() + 60;
            if grant.expires_at.is_some_and(|at| at <= soon) && !renew(config, &link, &mut grant).await? {
                return Ok(None);
            }

            grant.access().map(Some)
        })
        .await
}

/// The grant if the person still stands: not signed out everywhere, and still let in.
async fn standing<U: Account>(config: &SsoConfig, link: &Link) -> laravel::Result<Option<Grant>> {
    let revoked = state::revoked_at(&link.sub, link.audience).await?;
    if revoked.is_some_and(|at| link.signed_in_at <= at) {
        return Ok(None);
    }
    let Some(grant) = Grant::load(&link.grant).await? else {
        return Ok(None);
    };
    if !is_due(config, link, &grant).await? {
        return Ok(Some(grant));
    }

    // One request at a time asks the platform for a sign-in: each refresh token works once, and the
    // others then find the answer waiting.
    cache::lock(&format!("sso_sas:ask:{}", link.grant), 20_i64.seconds())?
        .block(10_i64.seconds())
        .get(async || ask::<U>(config, link).await)
        .await
}

async fn is_due(config: &SsoConfig, link: &Link, grant: &Grant) -> laravel::Result<bool> {
    let now = laravel::now().timestamp().as_second();

    Ok(now - grant.checked_at >= config.interval() || has_changed(link, grant).await?)
}

/// Whether the platform said something changed about them after we last asked.
async fn has_changed(link: &Link, grant: &Grant) -> laravel::Result<bool> {
    Ok(state::changed_at(&link.sub, link.audience)
        .await?
        .is_some_and(|at| at > grant.synced))
}

async fn ask<U: Account>(config: &SsoConfig, link: &Link) -> laravel::Result<Option<Grant>> {
    let Some(mut grant) = Grant::load(&link.grant).await? else {
        return Ok(None);
    };
    if !is_due(config, link, &grant).await? {
        return Ok(Some(grant));
    }
    let now = laravel::now().timestamp().as_second();
    let changed = state::changed_at(&link.sub, link.audience)
        .await?
        .filter(|at| *at > grant.synced);

    if grant.expires_at.is_some_and(|at| at <= now + 5) && !renew(config, link, &mut grant).await? {
        return Ok(None);
    }
    let mut answer = userinfo(config, &grant).await?;
    if answer.is_none() {
        // Whatever the lifetime said, the platform no longer takes this token.
        if !renew(config, link, &mut grant).await? {
            return Ok(None);
        }
        answer = userinfo(config, &grant).await?;
    }
    let Some(claims) = answer.filter(|claims| claims["sub"] == grant.sub.as_str()) else {
        return Ok(None);
    };

    grant.tenants = tenants_in(&claims, link.audience);
    grant.checked_at = now;
    if let Some(marker) = changed {
        U::sync(&identity_of(&claims, &grant)).await?;
        grant.synced = marker;
    }
    grant.save(&link.grant).await?;

    Ok(Some(grant))
}

fn identity_of(claims: &Value, grant: &Grant) -> Identity {
    Identity {
        sub: grant.sub.clone(),
        name: claims["name"].as_str().map(str::to_owned),
        email: claims["email"].as_str().map(str::to_owned),
        email_verified: claims["email_verified"].as_bool().unwrap_or(false),
        tenants: grant.tenants.clone(),
    }
}

/// The platform's answer for this access token, or `None` when it no longer accepts it.
async fn userinfo(config: &SsoConfig, grant: &Grant) -> laravel::Result<Option<Value>> {
    let response = client::get(format!("{}/api/oauth/userinfo", config.base()))
        .token(grant.access()?)
        .await?;

    match response.status().as_u16() {
        200 => Ok(Some(response.json()?)),
        401 | 403 => Ok(None),
        _ => Err(unreachable_platform()),
    }
}

/// New tokens for the refresh token, saved at once: it can be used only one time, and only by the
/// client it was issued to. Returns `false` when the platform refuses, which means the person has
/// to sign in again.
async fn renew(config: &SsoConfig, link: &Link, grant: &mut Grant) -> laravel::Result<bool> {
    let Some(refresh) = grant.refresh()? else {
        return Ok(false);
    };
    let Some(ours) = config.client(link.audience) else {
        return Ok(false);
    };
    let response = client::post(format!("{}/api/oauth/token", config.base()))
        .form([
            ("grant_type", "refresh_token"),
            ("client_id", ours.id),
            ("client_secret", ours.secret),
            ("refresh_token", refresh.as_str()),
        ])
        .await?;

    if response.status().as_u16() >= 500 {
        return Err(unreachable_platform());
    }
    let body: Value = response.json().unwrap_or_default();
    let Some(access) = body["access_token"].as_str().filter(|_| response.successful()) else {
        return Ok(false);
    };
    let now = laravel::now().timestamp().as_second();
    grant.use_tokens(Fresh {
        access,
        refresh: body["refresh_token"].as_str(),
        expires_at: body["expires_in"].as_i64().map(|seconds| now + seconds),
    })?;
    grant.save(&link.grant).await?;

    Ok(true)
}

fn unreachable_platform() -> laravel::Error {
    laravel::abort_with(503, "The sign-in platform could not be reached.")
}
