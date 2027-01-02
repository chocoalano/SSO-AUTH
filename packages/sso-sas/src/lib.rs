//! Single sign-on against a SAS platform for Laravel for Rust applications.
//!
//! Register [`service_provider`] in `with_providers`, implement [`Account`] for your user model,
//! and put [`Verify`] on the routes of signed-in people. How to use it is explained to developers
//! in the platform's superadmin panel.
//!
//! An application may let candidates in as well, through a second client at `/auth/sso-candidate/*`:
//! register `service_provider::<User>().with_candidates()` (see
//! [`SsoServiceProvider::with_candidates`]) and set `SSO_CANDIDATE_CLIENT_ID` and
//! `SSO_CANDIDATE_CLIENT_SECRET`. [`Sso::audience`] then says which client a session signed in through.

mod account;
mod config;
mod jwt;
mod notices;
mod sign_in;
mod state;
mod verify;

#[cfg(feature = "testing")]
pub mod testing;

use std::marker::PhantomData;

use laravel::config::{Config, Env};
use laravel::container::{Container, Registrar};
use laravel::foundation::ServiceProvider;

pub use account::{Account, Audience, Identity, Tenant};
pub use config::SsoConfig;
pub use jwt::{Expect, verify_signed};
pub use sign_in::{
    callback, candidate_callback, candidate_home, candidate_logout, candidate_redirect, home, logout, redirect,
};
pub use verify::{Sso, Verify, access_token};

/// The package's service provider, for your user model.
pub fn service_provider<U: Account>() -> SsoServiceProvider<U> {
    SsoServiceProvider {
        candidates: false,
        user: PhantomData,
    }
}

pub struct SsoServiceProvider<U> {
    candidates: bool,
    user: PhantomData<fn() -> U>,
}

impl<U> SsoServiceProvider<U> {
    /// Lets candidates in too, through the client in `SSO_CANDIDATE_*`, at `/auth/sso-candidate/*`
    /// and `/api/sso-candidate/*`. Without it, the package registers no route of theirs.
    #[must_use]
    pub fn with_candidates(mut self) -> Self {
        self.candidates = true;
        self
    }
}

impl<U: Account> ServiceProvider for SsoServiceProvider<U> {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.social().extend(Audience::Company.provider(), sign_in::Platform::of);

        app.routing().web(|route| {
            route.get("/auth/sso-sas/redirect", sign_in::redirect);
            route.get("/auth/sso-sas/callback", sign_in::callback::<U>);
            route.get("/auth/sso-sas/home", sign_in::home);
            route.post("/auth/sso-sas/logout", sign_in::logout::<U>);
        });
        app.routing().api(|route| {
            route.post("/sso-sas/backchannel-logout", notices::backchannel_logout::<U>);
            route.post("/sso-sas/events", notices::events::<U>);
        });

        if self.candidates {
            app.social()
                .extend(Audience::Candidate.provider(), sign_in::Platform::of);

            app.routing().web(|route| {
                route.get("/auth/sso-candidate/redirect", sign_in::candidate_redirect);
                route.get("/auth/sso-candidate/callback", sign_in::candidate_callback::<U>);
                route.get("/auth/sso-candidate/home", sign_in::candidate_home);
                route.post("/auth/sso-candidate/logout", sign_in::candidate_logout::<U>);
            });
            app.routing().api(|route| {
                route.post(
                    "/sso-candidate/backchannel-logout",
                    notices::candidate_backchannel_logout::<U>,
                );
                route.post("/sso-candidate/events", notices::candidate_events::<U>);
            });
        }
    }

    async fn boot(&self, app: &Container) -> laravel::Result<()> {
        let config = app.config();
        let sso = config.section::<SsoConfig>();

        if !may_reach(sso.base(), sso.allow_lan_http, sso.plain_http.as_deref()) {
            return Err(laravel::abort_with(500, "SSO_SAS_URL must be an https address."));
        }

        Ok(())
    }
}

/// HTTPS, or HTTP to this machine, or HTTP to a private network when that was asked for, or HTTP to
/// the one address that was named.
fn may_reach(base: &str, allow_lan_http: bool, plain_http: Option<&str>) -> bool {
    let Ok(url) = url::Url::parse(base) else {
        return false;
    };
    match (url.scheme(), url.host()) {
        ("https", Some(_)) => true,
        ("http", Some(_)) if plain_http.is_some_and(|named| named.trim_end_matches('/') == base) => true,
        ("http", Some(url::Host::Domain("localhost"))) => true,
        ("http", Some(url::Host::Ipv4(ip))) => ip.is_loopback() || (allow_lan_http && ip.is_private()),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::may_reach;

    #[test]
    fn https_and_this_machine_are_always_reachable() {
        assert!(may_reach("https://sso.example.com", false, None));
        assert!(may_reach("http://localhost:8000", false, None));
        assert!(may_reach("http://127.0.0.1:8000", false, None));
    }

    #[test]
    fn a_private_network_needs_to_be_asked_for() {
        for address in [
            "http://192.168.1.20:8000",
            "http://10.0.0.5:8000",
            "http://192.168.1.33:8000",
        ] {
            assert!(!may_reach(address, false, None), "{address}");
            assert!(may_reach(address, true, None), "{address}");
        }
    }

    #[test]
    fn anything_else_over_http_is_refused_even_when_asked_for() {
        for address in [
            "http://sso.example.com",
            "http://8.8.8.8:8000",
            "http://localhost.evil.com",
            "http://localhost@evil.com",
            "http://172.32.0.1:8000",
            "ftp://192.168.1.20",
            "not an address",
        ] {
            assert!(!may_reach(address, true, None), "{address}");
        }
    }

    #[test]
    fn one_public_address_can_be_named_and_only_that_one() {
        let named = Some("http://203.0.113.7:30005");
        assert!(may_reach("http://203.0.113.7:30005", false, named));
        assert!(may_reach(
            "http://203.0.113.7:30005",
            false,
            Some("http://203.0.113.7:30005/")
        ));

        for address in [
            "http://203.0.113.7:30006",
            "http://203.0.113.7",
            "http://203.0.113.70:30005",
            "http://sso.example.com:30005",
            "http://203.0.113.7:30005@evil.com",
        ] {
            assert!(!may_reach(address, false, named), "{address}");
        }
        for other in [None, Some(""), Some("true"), Some("http://203.0.113.8:30005")] {
            assert!(!may_reach("http://203.0.113.7:30005", false, other), "{other:?}");
        }
    }

    #[test]
    fn naming_an_address_only_opens_plain_http() {
        for address in ["ftp://203.0.113.7", "not an address", ""] {
            assert!(!may_reach(address, true, Some(address)), "{address}");
        }
    }
}
