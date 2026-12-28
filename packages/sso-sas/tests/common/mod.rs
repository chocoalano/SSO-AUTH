#![allow(dead_code)]

use laravel::auth::{Authenticatable, Authenticate, RememberToken};
use laravel::foundation::ApplicationBuilder;
use laravel::hash::PasswordHash;
use laravel::http::Json;
use laravel::http::Redirect;
use laravel::model::{create, model, update};
use laravel::session::Session;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::{Application, model as models};
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;
use sso_sas::{Account, Identity, Sso, SsoServiceProvider, Verify};

#[model]
#[derive(Authenticatable)]
pub struct User {
    pub id: i64,
    pub sub: String,
    pub name: String,
    pub email: String,
    #[serde(skip)]
    pub password: Option<PasswordHash>,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    #[default]
    pub suspended: bool,
    #[default]
    pub deleted: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Account for User {
    async fn sync(identity: &Identity) -> laravel::Result<Self> {
        let name = identity.name.clone().unwrap_or_default();
        let email = identity.email.clone().unwrap_or_default();

        User::update_or_create(User::sub.eq(identity.sub.as_str()), create!(User { name, email, .. })).await
    }

    async fn suspended(sub: &str, suspended: bool) -> laravel::Result<()> {
        update!(User::query().filter(User::sub.eq(sub)) { suspended }).await?;
        Ok(())
    }

    async fn deleted(sub: &str) -> laravel::Result<()> {
        update!(User::query().filter(User::sub.eq(sub)) { deleted: true }).await?;
        Ok(())
    }
}

pub fn configure(platform: &FakePlatform) -> ApplicationBuilder {
    configure_with(platform.env(), sso_sas::service_provider::<User>())
}

/// The application with these settings and this way of registering the package.
pub fn configure_with(
    envs: impl IntoIterator<Item = (&'static str, &'static str)>,
    sso: SsoServiceProvider<User>,
) -> ApplicationBuilder {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs(envs)
        .with_env("DATABASE_URL", "sqlite::memory:")
        .with_providers(|providers| {
            providers.add(sso);
        })
        .with_migrations(laravel::db::migrations!("tests/migrations"))
        .with_auth(|auth, _| {
            auth.session::<models::Users<User>>();
            auth.discover(env!("CARGO_CRATE_NAME"));
        })
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.get("/login", login);
                route
                    .get("/dashboard", dashboard)
                    .middleware((Authenticate, Verify::<User>::new()));
                route
                    .get("/token", token)
                    .middleware((Authenticate, Verify::<User>::new()));
                route
                    .get("/tenants/{tenant}", membership)
                    .middleware((Authenticate, Verify::<User>::new()));
            });
        })
        .refresh_database()
}

#[laravel::auth::page(login)]
pub async fn login() -> Redirect {
    Redirect::to("/auth/sso-sas/redirect")
}

async fn dashboard(sso: Sso) -> Json<Value> {
    Json(json!({
        "sub": sso.sub(),
        "audience": sso.audience(),
        "signed_in_at": sso.signed_in_at(),
        "tenants": sso.tenants().iter().map(|tenant| tenant.id.clone()).collect::<Vec<_>>(),
    }))
}

async fn membership(sso: Sso, Params(tenant): Params<String>) -> Json<Value> {
    Json(json!({ "member": sso.is_member(&tenant) }))
}

/// Stands in for application code that calls the platform for the signed-in person.
async fn token(session: Session) -> laravel::Result<Json<Value>> {
    Ok(Json(json!({ "token": sso_sas::access_token(&session).await? })))
}

pub fn tenant(id: &str, role: &str) -> sso_sas::Tenant {
    sso_sas::Tenant {
        id: id.to_owned(),
        slug: Some(id.to_owned()),
        name: Some(id.to_owned()),
        role: role.to_owned(),
        app_role: Some("user".to_owned()),
        permissions: vec!["demo.access".to_owned()],
    }
}

/// The application every test starts from. The platform only matters for its settings here: a test
/// makes its own `FakePlatform` inside the application, where it can serve it.
pub fn create() -> Application {
    configure(&FakePlatform::new()).create()
}

pub fn platform() -> FakePlatform {
    let platform = FakePlatform::new();
    platform
        .person("sub-sari", "Sari Wijaya", "sari@example.test")
        .grant("sub-sari", vec![tenant("toko-sari", "owner")]);

    platform
}

/// Goes to the platform and comes back with its code, the way a browser does.
pub async fn sign_in(app: &Application, platform: &FakePlatform, sub: &str) -> laravel::testing::TestResponse {
    sign_in_through(app, platform, "sso-sas", sub, None).await
}

/// The same through either door, `sso-sas` or `sso-candidate`, in a browser that may already hold
/// the cookies of an earlier response.
pub async fn sign_in_through(
    app: &Application,
    platform: &FakePlatform,
    door: &str,
    sub: &str,
    browser: Option<&laravel::testing::TestResponse>,
) -> laravel::testing::TestResponse {
    let mut start = app.get(format!("/auth/{door}/redirect"));
    if let Some(browser) = browser {
        start = start.with_cookies_from(browser);
    }
    let start = start.await;
    let location = start.header("location").expect("the redirect goes to the platform");
    let state = url::Url::parse(location)
        .unwrap()
        .query_pairs()
        .find(|(name, _)| name == "state")
        .map(|(_, state)| state.into_owned())
        .expect("the redirect carries a state");

    let code = platform.authorize(sub);

    app.get(format!("/auth/{door}/callback?code={code}&state={state}"))
        .with_cookies_from(&start)
        .await
}
