//! A fake platform, to test an application that signs in with `sso-sas` without a real one.
//!
//! Enable the `testing` feature in your dev-dependencies. [`FakePlatform`] answers the platform's
//! token, userinfo and key endpoints for both clients, and signs the logout and account messages it
//! would push.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use laravel::http::client::{self, HttpFake, Request};
use ring::rand::SystemRandom;
use ring::signature::{RSA_PKCS1_SHA256, RsaKeyPair};
use serde_json::{Value, json};

use crate::Tenant;

/// A key made for tests. It signs nothing real, so it is fine that it is public.
const KEY: &str = "MIIEowIBAAKCAQEA7Go45+4dkw1kw638EbrfDkJ6UuBlzDzsa8efKqa4ZzaHHRhbzq0oSQIh677mWrvphAoc3jPze/vy+HSS1zcaydVC8a4Zn2Ix4WoCMzQCi6yCofWPd7WzsoLqIz/bato/gim3DGkDPG05QZ6EyJ91/KREWIsgRYUoWhJaPSBM2pXWWWr90REPghfUkvPBjaB6RlRvJV6r4LN9He8gU560hFyPocHc6joBFIWE4h+ZvbLaF2dxtMu0Lg21+fbcmJDWDunJid5BM1+gtReVJ4jLM5JZ5jQfuLssdGhCvZjfERwmsau641TplQKHWSKvCyRKijRyvStjaGHJHF3UCedArQIDAQABAoIBABZhR9nM1Mfi8LMFeWNESXFUIbhOvdRDwC3Dy/GBrts2cjvy3l4GTlX6+bMTc0MLnuN9AZaXXGlURH/4qR3ufX61zYyLaqmH5ijsnCC0v7jxL7ydPmOas9QmSHvlw6Ot3W04/bcTCddij5UCqJdFYSn1cvLe2MM8A8HjEt/OevgGIJj1RI8ZohKp0Z3DPfrH+7NqM8YrUjrq3zwohHwyUvEd+AwwH8g0M4GBOMU/bcMTURLROg7d4AOxbyhH6O2R/0F9ESRzvkwYtXKnS/tmRmWdC+szAWzMuvYdDh/nK1cBGN3+1U4otmhLph5FfqTpOo0Lt0W6hBdWdlMMttXg5hECgYEA/CQwwMeYuJbFY0hB+RDIVY+8KmMxS2bcF/AXqo6u8TYzlEEfeSbChVe0FlF6jRaBP+HPj4xVsZWkh21GRVar74H8vLyBchDkhZiAAcvsaTJd140u4pEBiVPgfb9QqpX1bPLzN4BSqqpbyiNh92+BSVNT4c/7jc7otjG7wdxVSbsCgYEA8AhrsThrlPe0o3xXLb9yCYEJ3BkyzqPih7ctbVJwC8mVX/jOymoB+e8hOXsDqqwZ1A43IAy8Ch+H7fE/Jff+czLK8K4hcOUfG02VJ/YCUASxuPiB/puBMsW/4NkXYUlJZHL5FBlPohKsvxyD8HPdIFDcwbke7HczhGlvUkb/5LcCgYAPJJ1I9rPVYji4nb5YlwlxGhDS+uIbBTJyvZiuRaN8GSU/4ilhvVIxb/MA5CPYFWHt1EIC/Qqof7RB7e4qe+oXmFb1ftzHXPxciawmb3jjWIMKTxBhyxOsi70P0E2n8RmsUWsKCkrstQ6ONVHM6oV5Qefnx/XzrlmLl7EPE4yLwQKBgQDt1Oof5u9x4x4w/vrCcXbkw96pHq6g4PGL14xDTfOHOm2vcjAzj2X152LcOW8gpPXSj2M/dl67CRL+SJNxY4/TRPigEWlBG0T/IJgxyCfycTRHOrRTOnGBhT7h4zivRJZb2S/DInEs/aP8mJyCm8r2Qij6Khrh4hpBkNakh4T1cQKBgGP00A/0g8sfar/SUP4+FVRCFSj7aAWzugS/TRYcukMtBuldvar+8kl9MWPEFqkooKLU8ENNzMmlQE6PkwPQ6rzWDT7cD+97xGsdZieZNEA+DKvZjwA9djphgBgF6Kmc9cFdLbmQQociHwx/QtuSO9/fdF5WW1VhGmaGEBo0heAN";

const BACKCHANNEL: &str = "http://schemas.openid.net/event/backchannel-logout";

/// A pretend platform. Clone it freely: every clone is the same platform.
#[derive(Clone)]
pub struct FakePlatform(Arc<Shared>);

struct Shared {
    pair: RsaKeyPair,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    people: HashMap<String, Person>,
    codes: HashMap<String, String>,
    access: HashMap<String, Issued>,
    refresh: HashMap<String, Issued>,
    issued: u64,
    messages: u64,
    userinfo_calls: usize,
    refresh_calls: usize,
    refusing_refresh: bool,
    down: bool,
    candidates_hear_tenants: bool,
}

/// Whom a token was issued to, and to which client.
struct Issued {
    sub: String,
    client: &'static str,
}

struct Person {
    name: Option<String>,
    email: Option<String>,
    tenants: Vec<Tenant>,
    suspended: bool,
}

impl FakePlatform {
    pub const URL: &'static str = "https://sso.example.test";
    pub const CLIENT_ID: &'static str = "client-under-test";
    pub const CLIENT_SECRET: &'static str = "secret-under-test";
    /// The client candidates sign in through. Tied to no tenant, it hears about none.
    pub const CANDIDATE_CLIENT_ID: &'static str = "candidate-client-under-test";
    pub const CANDIDATE_CLIENT_SECRET: &'static str = "candidate-secret-under-test";

    pub fn new() -> Self {
        let der = STANDARD.decode(KEY).expect("the test key is base64");
        let pair = RsaKeyPair::from_der(&der).expect("the test key is a PKCS#1 RSA key");

        Self(Arc::new(Shared {
            pair,
            state: Mutex::default(),
        }))
    }

    /// The five settings an application needs, for `with_envs`.
    pub fn env(&self) -> [(&'static str, &'static str); 5] {
        [
            ("SSO_SAS_URL", Self::URL),
            ("SSO_SAS_CLIENT_ID", Self::CLIENT_ID),
            ("SSO_SAS_CLIENT_SECRET", Self::CLIENT_SECRET),
            ("SSO_CANDIDATE_CLIENT_ID", Self::CANDIDATE_CLIENT_ID),
            ("SSO_CANDIDATE_CLIENT_SECRET", Self::CANDIDATE_CLIENT_SECRET),
        ]
    }

    /// Answers the platform's endpoints for as long as the returned handle lives. Call it inside a
    /// test, and keep the handle in a variable.
    pub fn serve(&self) -> HttpFake {
        let token = self.clone();
        let userinfo = self.clone();
        let keys = self.clone();

        client::fake()
            .with("sso.example.test/api/oauth/token", move |request: &Request| {
                token.token(request)
            })
            .with("sso.example.test/api/oauth/userinfo", move |request: &Request| {
                userinfo.userinfo(request)
            })
            .with("sso.example.test/.well-known/jwks.json", move |_: &Request| keys.jwks())
    }

    /// Someone with an account at the platform.
    pub fn person(&self, sub: &str, name: &str, email: &str) -> &Self {
        self.state().people.insert(
            sub.to_owned(),
            Person {
                name: Some(name.to_owned()),
                email: Some(email.to_owned()),
                tenants: Vec::new(),
                suspended: false,
            },
        );

        self
    }

    /// The tenants that let them into the application now.
    pub fn grant(&self, sub: &str, tenants: Vec<Tenant>) -> &Self {
        self.person_mut(sub, |person| person.tenants = tenants);

        self
    }

    pub fn rename(&self, sub: &str, name: &str) -> &Self {
        self.person_mut(sub, |person| person.name = Some(name.to_owned()));

        self
    }

    /// The platform stops accepting their tokens and sign-ins.
    pub fn suspend(&self, sub: &str) -> &Self {
        self.person_mut(sub, |person| person.suspended = true);

        self
    }

    /// Every access token issued so far has run out. Refresh tokens still work.
    pub fn expire_access_tokens(&self) {
        self.state().access.clear();
    }

    /// The candidates' client is tied to the catalogue by mistake (`--app`): its userinfo lists
    /// tenants too, as the company client's does.
    pub fn tie_candidate_client_to_the_catalogue(&self) {
        self.state().candidates_hear_tenants = true;
    }

    /// The platform refuses every refresh token, as it does one used twice.
    pub fn refuse_refresh_tokens(&self) {
        self.state().refusing_refresh = true;
    }

    /// The platform answers every request with a server error.
    pub fn go_down(&self) {
        self.state().down = true;
    }

    pub fn userinfo_calls(&self) -> usize {
        self.state().userinfo_calls
    }

    pub fn refresh_calls(&self) -> usize {
        self.state().refresh_calls
    }

    /// The code the platform hands back to the callback after the person approves.
    pub fn authorize(&self, sub: &str) -> String {
        let mut state = self.state();
        state.issued += 1;
        let code = format!("code-{}", state.issued);
        state.codes.insert(code.clone(), sub.to_owned());

        code
    }

    /// A `logout_token` as the platform pushes it when someone signs out.
    pub fn logout_token(&self, sub: &str) -> String {
        self.message(sub, BACKCHANNEL, json!({}))
    }

    /// A security event token, such as `account-updated` with `{"changed": ["email"]}`.
    pub fn event_token(&self, sub: &str, event: &str, details: Value) -> String {
        self.message(sub, &format!("urn:sas:event:{event}"), details)
    }

    fn message(&self, sub: &str, event: &str, details: Value) -> String {
        let now = laravel::now().timestamp().as_second();
        let number = {
            let mut state = self.state();
            state.messages += 1;
            state.messages
        };

        self.sign(&json!({
            "iss": Self::URL,
            "aud": Self::CLIENT_ID,
            "sub": sub,
            "iat": now,
            "jti": format!("jti-{sub}-{number}"),
            "events": { event: details },
        }))
    }

    /// Signs any claims with the platform's key, for a message the platform would not send: one
    /// for another application, or from long ago.
    pub fn sign(&self, claims: &Value) -> String {
        let header = json!({ "alg": "RS256", "typ": "JWT", "kid": "test-key" });

        self.sign_with(&header, claims)
    }

    /// Signs with a header of your choosing, such as one that claims `alg: none`.
    pub fn sign_with(&self, header: &Value, claims: &Value) -> String {
        let message = format!(
            "{}.{}",
            URL_SAFE_NO_PAD.encode(header.to_string()),
            URL_SAFE_NO_PAD.encode(claims.to_string())
        );
        let mut signature = vec![0; self.0.pair.public().modulus_len()];
        self.0
            .pair
            .sign(
                &RSA_PKCS1_SHA256,
                &SystemRandom::new(),
                message.as_bytes(),
                &mut signature,
            )
            .expect("the test key signs");

        format!("{message}.{}", URL_SAFE_NO_PAD.encode(signature))
    }

    fn token(&self, request: &Request) -> client::FakeResponse {
        let mut state = self.state();
        if state.down {
            return client::response().status(503);
        }
        let data = request.data();
        let Some(client_id) = Self::client_of(&data) else {
            return client::response()
                .status(401)
                .json(json!({ "error": "invalid_client" }));
        };
        let grant = data["grant_type"].as_str().unwrap_or_default();

        let sub = match grant {
            "authorization_code" => data["code"].as_str().and_then(|code| state.codes.remove(code)),
            "refresh_token" => {
                state.refresh_calls += 1;
                let used = data["refresh_token"]
                    .as_str()
                    .and_then(|token| state.refresh.remove(token));
                used.filter(|issued| issued.client == client_id && !state.refusing_refresh)
                    .map(|issued| issued.sub)
            }
            _ => None,
        };
        let Some(sub) = sub.filter(|sub| state.people.get(sub).is_some_and(|person| !person.suspended)) else {
            return client::response().status(400).json(json!({ "error": "invalid_grant" }));
        };

        state.issued += 1;
        let (access, refresh) = (format!("access-{}", state.issued), format!("refresh-{}", state.issued));
        let issued = |sub: String| Issued { sub, client: client_id };
        state.access.insert(access.clone(), issued(sub.clone()));
        state.refresh.insert(refresh.clone(), issued(sub));

        client::response().json(json!({
            "access_token": access,
            "refresh_token": refresh,
            "token_type": "Bearer",
            "expires_in": 900,
            "scope": "openid profile email",
        }))
    }

    fn userinfo(&self, request: &Request) -> client::FakeResponse {
        let mut state = self.state();
        if state.down {
            return client::response().status(503);
        }
        state.userinfo_calls += 1;
        let token = request
            .header("authorization")
            .and_then(|value| value.strip_prefix("Bearer "))
            .unwrap_or_default();
        let person = state
            .access
            .get(token)
            .and_then(|issued| state.people.get(&issued.sub).map(|person| (issued, person)));
        let Some((issued, person)) = person.filter(|(_, person)| !person.suspended) else {
            return client::response().status(401).json(json!({ "error": "invalid_token" }));
        };

        let mut claims = json!({
            "sub": issued.sub,
            "aud": issued.client,
            "name": person.name,
            "email": person.email,
            "email_verified": true,
        });
        if issued.client == Self::CLIENT_ID || state.candidates_hear_tenants {
            claims["tenants"] = json!(person.tenants);
        }

        client::response().json(claims)
    }

    /// The client a token request comes from, when its id and secret are both right.
    fn client_of(data: &Value) -> Option<&'static str> {
        [
            (Self::CLIENT_ID, Self::CLIENT_SECRET),
            (Self::CANDIDATE_CLIENT_ID, Self::CANDIDATE_CLIENT_SECRET),
        ]
        .into_iter()
        .find(|(id, secret)| data["client_id"] == *id && data["client_secret"] == *secret)
        .map(|(id, _)| id)
    }

    fn jwks(&self) -> client::FakeResponse {
        let public: ring::rsa::PublicKeyComponents<Vec<u8>> = self.0.pair.public().into();

        client::response().json(json!({ "keys": [{
            "kty": "RSA",
            "use": "sig",
            "alg": "RS256",
            "kid": "test-key",
            "n": URL_SAFE_NO_PAD.encode(&public.n),
            "e": URL_SAFE_NO_PAD.encode(&public.e),
        }]}))
    }

    fn person_mut(&self, sub: &str, change: impl FnOnce(&mut Person)) {
        change(
            self.state()
                .people
                .get_mut(sub)
                .unwrap_or_else(|| panic!("add {sub} with `person` first")),
        );
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Default for FakePlatform {
    fn default() -> Self {
        Self::new()
    }
}
