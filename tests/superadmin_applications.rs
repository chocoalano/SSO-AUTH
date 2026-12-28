use app::actions::{billing, oauth};
use app::models::{OauthClient, User};
use app::support::catalog::Catalog;
use laravel::http::client;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

const SECRET: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
const CALLBACK: &str = "http://localhost:4001/callback";
const EVENTS: &str = "http://localhost:4001/events";

async fn superadmin() -> laravel::Result<User> {
    let user = User::factory().with_two_factor(SECRET).superadmin().create().await?;

    User::find_or_fail(user.id).await
}

fn fresh() -> Value {
    json!({ "auth_time": laravel::now().timestamp().as_second() })
}

async fn post(app: &Application, admin: &User, path: &str, body: Value) -> TestResponse {
    app.post(path).acting_as(admin).with_session(fresh()).json(body).await
}

async fn put(app: &Application, admin: &User, path: &str, body: Value) -> TestResponse {
    app.put(path).acting_as(admin).with_session(fresh()).json(body).await
}

fn new_application() -> Value {
    json!({
        "app_code": "dms",
        "area": "Arsip dokumen",
        "summary": "Surat dan kontrak perusahaan.",
        "group": "operasional",
        "requires": ["HRMS"],
        "reason": "produk baru",
    })
}

fn new_client() -> Value {
    json!({
        "name": "Portal Karyawan",
        "redirect_uris": format!("{CALLBACK}\nhttp://localhost:4001/callback-2"),
        "post_logout_redirect_uri": "http://localhost:4001/",
        "confidential": true,
        "app_code": "HRMS",
        "launch_url": "http://localhost:4001/",
        "backchannel_logout_uri": "http://localhost:4001/backchannel-logout",
        "events_uri": EVENTS,
        "reason": "aplikasi baru tersambung",
    })
}

async fn listening_client() -> laravel::Result<OauthClient> {
    let (client, _) = oauth::register_client("Portal", &[CALLBACK.to_owned()], None, true).await?;

    oauth::set_notification_uris(client, None, Some(EVENTS)).await
}

#[laravel::test]
async fn the_operator_offers_prices_and_retires_applications(app: Application) -> laravel::Result<()> {
    let admin = superadmin().await?;

    post(&app, &admin, "/superadmin/applications", new_application())
        .await
        .assert_redirect();
    app.get("/superadmin/applications")
        .acting_as(&admin)
        .await
        .assert_inertia()
        .component("superadmin/Applications")
        .has_count("applications", 10);

    let mut changed = new_application();
    changed["area"] = json!("Dokumen perusahaan");
    put(&app, &admin, "/superadmin/applications/DMS", changed)
        .await
        .assert_redirect();
    assert_eq!(
        Catalog::load().await?.find("DMS").expect("DMS").area,
        "Dokumen perusahaan"
    );

    put(
        &app,
        &admin,
        "/superadmin/applications/DMS/price",
        json!({ "amount": 150000, "reason": "mulai dijual" }),
    )
    .await
    .assert_redirect();
    app.assert_database_has("app_prices", json!({ "app_code": "DMS", "monthly_amount": 150000 }))
        .await;
    assert!(billing::enforced() || billing::prices().await?.is_empty());

    post(
        &app,
        &admin,
        "/superadmin/applications/DMS/retirement",
        json!({ "reason": "dihentikan" }),
    )
    .await
    .assert_redirect();
    assert!(Catalog::load().await?.find("DMS").expect("DMS").is_retired());
    app.delete("/superadmin/applications/DMS/retirement")
        .acting_as(&admin)
        .with_session(fresh())
        .json(json!({ "reason": "dibuka lagi" }))
        .await
        .assert_redirect();
    assert!(!Catalog::load().await?.find("DMS").expect("DMS").is_retired());

    post(&app, &admin, "/superadmin/applications", new_application())
        .await
        .assert_invalid(&["app_code"]);

    Ok(())
}

#[laravel::test]
async fn a_client_is_registered_and_its_secret_shown_once(app: Application) -> laravel::Result<()> {
    let admin = superadmin().await?;

    let created = post(&app, &admin, "/superadmin/clients", new_client()).await;
    let client = OauthClient::first_where(OauthClient::name.eq("Portal Karyawan"))
        .await?
        .expect("registered");
    let page = format!("/superadmin/clients/{}", client.id);
    created
        .assert_redirect_to(&page)
        .assert_session_present("client_secret");
    assert_eq!(client.app_code.as_deref(), Some("HRMS"));
    assert_eq!(client.events_uri.as_deref(), Some(EVENTS));
    assert!(client.allows_redirect_to("http://localhost:4001/callback-2"));

    app.get(&page)
        .acting_as(&admin)
        .with_cookies_from(&created)
        .await
        .assert_inertia()
        .component("superadmin/Client")
        .equals("client.name", "Portal Karyawan")
        .equals("secret", created.session("client_secret").cloned().expect("flashed"));
    app.get(&page)
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals("secret", Value::Null);

    Ok(())
}

#[laravel::test]
async fn a_client_with_an_unsafe_address_is_not_saved(app: Application) -> laravel::Result<()> {
    let admin = superadmin().await?;

    for (field, value) in [
        ("redirect_uris", "http://jahat.example.com/callback"),
        ("redirect_uris", ""),
        ("events_uri", "http://jahat.example.com/events"),
        ("launch_url", "javascript:alert(1)"),
    ] {
        let mut body = new_client();
        body[field] = json!(value);

        post(&app, &admin, "/superadmin/clients", body)
            .await
            .assert_invalid(&[field]);
    }
    assert_eq!(OauthClient::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn a_client_is_changed_and_its_secret_replaced(app: Application) -> laravel::Result<()> {
    let admin = superadmin().await?;
    let client = listening_client().await?;
    let old = client.secret_hash.clone();
    let path = format!("/superadmin/clients/{}", client.id);

    let mut body = new_client();
    body["app_code"] = json!(null);
    put(&app, &admin, &path, body).await.assert_redirect();
    let client = OauthClient::find_or_fail(client.id).await?;
    assert_eq!(client.name, "Portal Karyawan");
    assert_eq!(client.app_code, None);

    post(
        &app,
        &admin,
        &format!("{path}/secret"),
        json!({ "revoke_old": false, "reason": "rotasi berkala" }),
    )
    .await
    .assert_redirect_to(&path)
    .assert_session_present("client_secret");
    assert_ne!(OauthClient::find_or_fail(client.id).await?.secret_hash, old);

    Ok(())
}

#[laravel::test]
async fn a_disabled_client_is_shut_out_everywhere(app: Application) -> laravel::Result<()> {
    let admin = superadmin().await?;
    let (client, secret) = oauth::register_client("Portal", &[CALLBACK.to_owned()], None, true).await?;
    let secret = secret.expect("a secret");
    let user = User::factory().create().await?;
    let tokens = oauth::issue_tokens(client.id, user.id).await?;
    let path = format!("/superadmin/clients/{}/suspension", client.id);
    let authorize = format!(
        "/oauth/authorize?response_type=code&client_id={}&redirect_uri={CALLBACK}&state=s&code_challenge={}&code_challenge_method=S256",
        client.client_id,
        "a".repeat(43)
    );

    post(&app, &admin, &path, json!({ "reason": "kontrak berakhir" }))
        .await
        .assert_redirect();

    app.get("/api/oauth/userinfo")
        .token(&tokens.access_token)
        .await
        .assert_unauthorized();
    app.post("/api/oauth/token")
        .form([
            ("grant_type", "refresh_token"),
            ("client_id", client.client_id.as_str()),
            ("client_secret", secret.as_str()),
            ("refresh_token", tokens.refresh_token.as_str()),
        ])
        .await
        .assert_unauthorized();
    app.get(&authorize).acting_as(&user).await.assert_status(400);

    app.delete(&path)
        .acting_as(&admin)
        .with_session(fresh())
        .form([("reason", "kontrak diperpanjang")])
        .await
        .assert_redirect();
    app.get(&authorize).acting_as(&user).await.assert_redirect();
    // Switching it back on doesn't bring old tokens back.
    app.get("/api/oauth/userinfo")
        .token(&tokens.access_token)
        .await
        .assert_unauthorized();

    Ok(())
}

#[laravel::test]
async fn every_token_of_a_client_can_be_revoked(app: Application) -> laravel::Result<()> {
    let admin = superadmin().await?;
    let client = listening_client().await?;
    let user = User::factory().create().await?;
    let tokens = oauth::issue_tokens(client.id, user.id).await?;

    app.delete(format!("/superadmin/clients/{}/tokens", client.id))
        .acting_as(&admin)
        .with_session(fresh())
        .form([("reason", "dugaan kebocoran")])
        .await
        .assert_redirect();

    app.get("/api/oauth/userinfo")
        .token(&tokens.access_token)
        .await
        .assert_unauthorized();

    Ok(())
}

#[laravel::test]
async fn a_test_notice_shows_whether_the_application_hears(app: Application) -> laravel::Result<()> {
    let admin = superadmin().await?;
    let client = listening_client().await?;
    let path = format!("/superadmin/clients/{}/test-notice", client.id);
    let http = client::fake().with("localhost:4001/events", client::sequence().push(202).push(500));

    post(&app, &admin, &path, json!({ "reason": "uji sambungan" }))
        .await
        .assert_redirect()
        .assert_session_present("status");
    post(&app, &admin, &path, json!({ "reason": "uji sambungan" }))
        .await
        .assert_invalid(&["notice"]);

    assert_eq!(http.sent().len(), 2);
    app.assert_database_has(
        "notification_deliveries",
        json!({ "oauth_client_id": client.id, "delivered": true }),
    )
    .await;
    app.assert_database_has(
        "notification_deliveries",
        json!({ "oauth_client_id": client.id, "delivered": false }),
    )
    .await;
    app.get(format!("/superadmin/clients/{}", client.id))
        .acting_as(&admin)
        .await
        .assert_inertia()
        .has_count("deliveries", 2)
        .equals("stats.delivered", 1)
        .equals("stats.failed", 1);

    Ok(())
}

#[laravel::test]
async fn a_mobile_client_keeps_its_own_scheme_when_edited(app: Application) -> laravel::Result<()> {
    let admin = superadmin().await?;
    let mut body = new_client();
    body["confidential"] = json!(false);
    body["redirect_uris"] = json!("com.example.essmobile://callback");

    post(&app, &admin, "/superadmin/clients", body.clone())
        .await
        .assert_redirect()
        .assert_session_missing("client_secret");
    let client = OauthClient::first_where(OauthClient::name.eq("Portal Karyawan"))
        .await?
        .expect("registered");

    // The edit form does not say again what kind of client it is.
    body.as_object_mut().expect("fields").remove("confidential");
    put(&app, &admin, &format!("/superadmin/clients/{}", client.id), body)
        .await
        .assert_redirect();
    let client = OauthClient::find_or_fail(client.id).await?;
    assert!(client.allows_redirect_to("com.example.essmobile://callback"));

    Ok(())
}
