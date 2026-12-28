use app::mail::SecurityNotice;
use app::models::{Passkey, User};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use laravel::mail;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use ring::rand::SystemRandom;
use ring::signature::{ECDSA_P256_SHA256_ASN1_SIGNING, EcdsaKeyPair, KeyPair, RSA_PKCS1_SHA256, RsaKeyPair};
use rsa::pkcs8::{EncodePrivateKey, EncodePublicKey};
use serde_json::Value;
use sha2::{Digest, Sha256};

const PRESENT: u8 = 0x01;
const VERIFIED: u8 = 0x04;
const HAS_CREDENTIAL: u8 = 0x40;
const SECRET: &str = "JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP";

enum Key {
    Elliptic(EcdsaKeyPair),
    Rsa(RsaKeyPair),
}

/// What a phone or security key does, in software.
struct Authenticator {
    id: Vec<u8>,
    key: Key,
    public_key: Vec<u8>,
    algorithm: i32,
}

impl Authenticator {
    fn new(id: &str) -> Self {
        let random = SystemRandom::new();
        let document = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &random).unwrap();
        let pair = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, document.as_ref(), &random).unwrap();
        // The fixed SubjectPublicKeyInfo header of a P-256 key, then the point.
        let mut public_key = vec![
            0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a, 0x86, 0x48,
            0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
        ];
        public_key.extend_from_slice(pair.public_key().as_ref());

        Self {
            id: id.as_bytes().to_vec(),
            key: Key::Elliptic(pair),
            public_key,
            algorithm: -7,
        }
    }

    fn rsa(id: &str) -> Self {
        let key = rsa::RsaPrivateKey::new(&mut rsa::rand_core::OsRng, 2048).unwrap();
        let pair = RsaKeyPair::from_pkcs8(key.to_pkcs8_der().unwrap().as_bytes()).unwrap();

        Self {
            id: id.as_bytes().to_vec(),
            key: Key::Rsa(pair),
            public_key: key.to_public_key().to_public_key_der().unwrap().as_bytes().to_vec(),
            algorithm: -257,
        }
    }

    fn sign(&self, message: &[u8]) -> Vec<u8> {
        let random = SystemRandom::new();
        match &self.key {
            Key::Elliptic(pair) => pair.sign(&random, message).unwrap().as_ref().to_vec(),
            Key::Rsa(pair) => {
                let mut signature = vec![0; pair.public().modulus_len()];
                pair.sign(&RSA_PKCS1_SHA256, &random, message, &mut signature).unwrap();

                signature
            }
        }
    }
}

fn encoded(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

fn origin() -> String {
    url::Url::parse(&laravel::config().app.url)
        .unwrap()
        .origin()
        .ascii_serialization()
}

fn client_data(kind: &str, challenge: &str, origin: &str) -> Vec<u8> {
    json!({ "type": kind, "challenge": challenge, "origin": origin, "crossOrigin": false })
        .to_string()
        .into_bytes()
}

fn authenticator_data(flags: u8, counter: u32, credential: Option<&[u8]>) -> Vec<u8> {
    let host = url::Url::parse(&laravel::config().app.url).unwrap();
    let mut data = Sha256::digest(host.host_str().unwrap().as_bytes()).to_vec();
    data.push(flags);
    data.extend_from_slice(&counter.to_be_bytes());
    if let Some(id) = credential {
        data.extend_from_slice(&[0; 16]);
        data.extend_from_slice(&u16::try_from(id.len()).unwrap().to_be_bytes());
        data.extend_from_slice(id);
    }

    data
}

async fn person() -> laravel::Result<User> {
    let user = User::factory().create().await?;

    User::find_or_fail(user.id).await
}

async fn ask_to_add(app: &Application, user: &User, password: &str) -> TestResponse {
    app.post("/account/passkeys/challenge")
        .acting_as(user)
        .json(json!({ "current_password": password }))
        .await
}

async fn add(app: &Application, user: &User, authenticator: &Authenticator) -> TestResponse {
    let options = ask_to_add(app, user, "password").await;
    options.assert_ok();
    assert_eq!(options.json()["rp"]["name"], "Acme Suite");
    let challenge = options.json()["challenge"].as_str().unwrap().to_owned();
    let data = authenticator_data(PRESENT | VERIFIED | HAS_CREDENTIAL, 0, Some(&authenticator.id));

    app.post("/account/passkeys")
        .acting_as(user)
        .with_cookies_from(&options)
        .from("/account")
        .json(json!({
            "name": "Ponsel saya",
            "client_data_json": encoded(&client_data("webauthn.create", &challenge, &origin())),
            "authenticator_data": encoded(&data),
            "public_key": encoded(&authenticator.public_key),
            "algorithm": authenticator.algorithm,
        }))
        .await
}

/// What the authenticator answers, with anything an attacker or a fault could change left open.
struct Assertion {
    origin: String,
    flags: u8,
    counter: u32,
    tampered: bool,
}

impl Default for Assertion {
    fn default() -> Self {
        Self {
            origin: origin(),
            flags: PRESENT | VERIFIED,
            counter: 0,
            tampered: false,
        }
    }
}

async fn challenge(app: &Application) -> (TestResponse, String) {
    let options = app.get("/login/passkey").await;
    options.assert_ok();
    let challenge = options.json()["challenge"].as_str().unwrap().to_owned();

    (options, challenge)
}

fn answer(authenticator: &Authenticator, challenge: &str, assertion: Assertion) -> Value {
    let client = client_data("webauthn.get", challenge, &assertion.origin);
    let data = authenticator_data(assertion.flags, assertion.counter, None);
    let mut message = data.clone();
    message.extend_from_slice(&Sha256::digest(&client));
    let mut signature = authenticator.sign(&message);
    if assertion.tampered {
        *signature.last_mut().unwrap() ^= 1;
    }

    json!({
        "credential_id": encoded(&authenticator.id),
        "client_data_json": encoded(&client),
        "authenticator_data": encoded(&data),
        "signature": encoded(&signature),
    })
}

async fn sign_in(app: &Application, authenticator: &Authenticator, assertion: Assertion) -> TestResponse {
    let (session, challenge) = challenge(app).await;

    app.post("/login/passkey")
        .with_cookies_from(&session)
        .from("/login")
        .json(answer(authenticator, &challenge, assertion))
        .await
}

fn assert_refused(response: &TestResponse) {
    response.assert_invalid(&["passkey"]).assert_guest();
}

#[laravel::test]
async fn adding_a_passkey_needs_the_password(app: Application) -> laravel::Result<()> {
    let user = person().await?;

    ask_to_add(&app, &user, "salah-total").await.assert_unprocessable();

    // Without a challenge from a confirmed password, nothing can be stored.
    app.post("/account/passkeys")
        .acting_as(&user)
        .from("/account")
        .json(json!({
            "name": "Curian",
            "client_data_json": encoded(&client_data("webauthn.create", "tebakan", &origin())),
            "authenticator_data": encoded(&authenticator_data(PRESENT | VERIFIED | HAS_CREDENTIAL, 0, Some(b"x"))),
            "public_key": encoded(&Authenticator::new("x").public_key),
            "algorithm": -7,
        }))
        .await
        .assert_invalid(&["passkey"]);

    app.assert_database_count("passkeys", 0).await;

    Ok(())
}

#[laravel::test]
async fn a_passkey_signs_in_without_password_or_code(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory().with_two_factor(SECRET).create().await?;
    let user = User::find_or_fail(user.id).await?;
    let authenticator = Authenticator::new("ponsel");

    add(&app, &user, &authenticator).await.assert_redirect_to("/account");
    mail.assert_queued_where::<SecurityNotice>(|email| email.has_to(&user.email));
    app.get("/account")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("passkeys.0.name", "Ponsel saya");

    sign_in(&app, &authenticator, Assertion::default())
        .await
        .assert_redirect_to("/tenants")
        .assert_authenticated_as(&user);
    app.assert_database_has("audit_events", json!({ "action": "login", "user_id": user.id }))
        .await;

    Ok(())
}

#[laravel::test]
async fn keys_signing_with_rsa_work_too(app: Application) -> laravel::Result<()> {
    let user = person().await?;
    let authenticator = Authenticator::rsa("windows");
    add(&app, &user, &authenticator).await.assert_redirect();

    sign_in(&app, &authenticator, Assertion::default())
        .await
        .assert_authenticated_as(&user);

    Ok(())
}

#[laravel::test]
async fn only_a_genuine_answer_for_this_site_signs_in(app: Application) -> laravel::Result<()> {
    let user = person().await?;
    let authenticator = Authenticator::new("ponsel");
    add(&app, &user, &authenticator).await.assert_redirect();

    // A page imitating ESAS can't get an answer that works here.
    let elsewhere = Assertion {
        origin: "https://esas-masuk.example".to_owned(),
        ..Assertion::default()
    };
    assert_refused(&sign_in(&app, &authenticator, elsewhere).await);

    let unverified = Assertion {
        flags: PRESENT,
        ..Assertion::default()
    };
    assert_refused(&sign_in(&app, &authenticator, unverified).await);

    let tampered = Assertion {
        tampered: true,
        ..Assertion::default()
    };
    assert_refused(&sign_in(&app, &authenticator, tampered).await);

    assert_refused(&sign_in(&app, &Authenticator::new("orang-lain"), Assertion::default()).await);
    assert_refused(&sign_in(&app, &Authenticator::new("ponsel"), Assertion::default()).await);

    Ok(())
}

#[laravel::test]
async fn an_answer_cannot_be_used_twice(app: Application) -> laravel::Result<()> {
    let user = person().await?;
    let authenticator = Authenticator::new("ponsel");
    add(&app, &user, &authenticator).await.assert_redirect();
    let (session, challenge) = challenge(&app).await;
    let answer = answer(&authenticator, &challenge, Assertion::default());
    let submit = |session: TestResponse| {
        let answer = answer.clone();
        let app = &app;
        async move {
            app.post("/login/passkey")
                .with_cookies_from(&session)
                .from("/login")
                .json(answer)
                .await
        }
    };
    let first = submit(session).await;
    first.assert_authenticated_as(&user);

    // Even replayed with the cookie that held the challenge...
    let (fresh_session, _) = self::challenge(&app).await;
    assert_refused(&submit(fresh_session).await);

    Ok(())
}

#[laravel::test]
async fn a_counter_going_backwards_means_a_copied_key(app: Application) -> laravel::Result<()> {
    let user = person().await?;
    let authenticator = Authenticator::new("kunci");
    add(&app, &user, &authenticator).await.assert_redirect();
    let at = |counter| Assertion {
        counter,
        ..Assertion::default()
    };

    sign_in(&app, &authenticator, at(5))
        .await
        .assert_authenticated_as(&user);
    assert_refused(&sign_in(&app, &authenticator, at(5)).await);
    assert_refused(&sign_in(&app, &authenticator, at(3)).await);
    sign_in(&app, &authenticator, at(6))
        .await
        .assert_authenticated_as(&user);

    Ok(())
}

#[laravel::test]
async fn a_suspended_account_cannot_sign_in_with_its_passkey(app: Application) -> laravel::Result<()> {
    let user = person().await?;
    let authenticator = Authenticator::new("ponsel");
    add(&app, &user, &authenticator).await.assert_redirect();
    app::actions::accounts::suspend(user).await?;

    assert_refused(&sign_in(&app, &authenticator, Assertion::default()).await);

    Ok(())
}

#[laravel::test]
async fn removing_a_passkey_needs_the_password_and_ownership(app: Application) -> laravel::Result<()> {
    let user = person().await?;
    let other = person().await?;
    let authenticator = Authenticator::new("ponsel");
    add(&app, &user, &authenticator).await.assert_redirect();
    let passkey = Passkey::first_where(Passkey::user_id.eq(user.id)).await?.unwrap();
    let remove = |user: &User, password: &str| {
        app.delete(format!("/account/passkeys/{}", passkey.id))
            .acting_as(user)
            .from("/account")
            .json(json!({ "current_password": password }))
    };

    remove(&other, "password").await.assert_not_found();
    remove(&user, "salah-total").await.assert_invalid(&["current_password"]);
    app.assert_database_count("passkeys", 1).await;

    remove(&user, "password").await.assert_redirect_to("/account");
    app.assert_database_count("passkeys", 0).await;
    assert_refused(&sign_in(&app, &authenticator, Assertion::default()).await);

    Ok(())
}
