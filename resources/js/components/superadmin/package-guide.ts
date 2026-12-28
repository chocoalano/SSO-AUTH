/** The snippets of the `sso-sas` guide. `url` is this platform's own address. */

export const dependency = `[dependencies]
sso-sas = { path = "../platform/packages/sso-sas" }

[dev-dependencies]
sso-sas = { path = "../platform/packages/sso-sas", features = ["testing"] }`;

export const environment = (url: string) => `SSO_SAS_URL=${url}
SSO_SAS_CLIENT_ID=<Client ID dari platform>
SSO_SAS_CLIENT_SECRET=<Client secret dari platform>`;

export const provider = `use sso_sas::service_provider;

use crate::models::User;

Application::configure()
    .with_providers(|providers| {
        providers.add(service_provider::<User>());
    })`;

export const migration = `tx.schema()
    .alter("users", |table| {
        // Pengenal tetap dari platform. Email boleh berubah, sub tidak.
        table.string("sub").nullable().unique();
        table.string("password").nullable().change();
    })
    .await?;`;

export const account = `use laravel::model::create;
use sso_sas::{Account, Identity};

impl Account for User {
    /// Dipanggil tiap kali orang masuk, dan saat platform mengabarkan perubahan akunnya.
    async fn sync(identity: &Identity) -> laravel::Result<Self> {
        let name = identity.name.clone().unwrap_or_default();
        let email = identity.email.clone().unwrap_or_default();

        User::update_or_create(
            User::sub.eq(identity.sub.as_str()),
            create!(User { name, email, .. }),
        )
        .await
    }

    // Opsional: platform menangguhkan atau memulihkan akun.
    async fn suspended(sub: &str, suspended: bool) -> laravel::Result<()> {
        update!(User::query().filter(User::sub.eq(sub)) { suspended }).await?;
        Ok(())
    }

    // Opsional: platform menghapus akun. Hapus atau anonimkan data orang itu.
    async fn deleted(sub: &str) -> laravel::Result<()> {
        // ...
        Ok(())
    }
}`;

export const login = `use laravel::http::Redirect;

#[laravel::auth::page(login)]
pub async fn show() -> Redirect {
    Redirect::to("/auth/sso-sas/redirect")
}`;

export const routes = `use laravel::auth::Authenticate;
use sso_sas::Verify;

route
    .middleware((Authenticate, Verify::<User>::new()))
    .group(|route| {
        route.get("/dashboard", dashboard::show);
        route.get("/tenants/{tenant}/reports", reports::index);
    });`;

export const handler = `use sso_sas::Sso;

pub async fn index(sso: Sso, Params(tenant): Params<String>) -> laravel::Result<Page> {
    // Orang ini bukan anggota tenant itu, atau tidak diberi akses ke aplikasi ini.
    laravel::abort_unless(sso.is_member(&tenant), 404)?;
    laravel::abort_unless(sso.can(&tenant, "hrms.access"), 403)?;

    // sso.sub()       pengenal akun di platform
    // sso.tenants()   semua tenant yang membuka aplikasi ini bagi orang itu
    // sso.is_admin()  true bila level mereka di aplikasi ini "admin"
    // ...
}`;

export const signOut = `import { Link } from '@inertiajs/react';

<Link href="/auth/sso-sas/logout" method="post" as="button">
    Keluar
</Link>`;

export const testing = `use sso_sas::testing::FakePlatform;

fn create() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs(FakePlatform::new().env())
        // ... penyedia layanan dan rute aplikasi Anda
        .create()
}

#[laravel::test(app = create)]
async fn orang_masuk_lewat_platform(app: Application) {
    let platform = FakePlatform::new();
    platform
        .person("sub-sari", "Sari Wijaya", "sari@example.test")
        .grant("sub-sari", vec![tenant("toko-sari", "owner")]);
    let _fake = platform.serve(); // simpan di variabel

    let start = app.get("/auth/sso-sas/redirect").await;
    let state = /* parameter state dari header location */;
    let code = platform.authorize("sub-sari");

    let masuk = app
        .get(format!("/auth/sso-sas/callback?code={code}&state={state}"))
        .with_cookies_from(&start)
        .await;

    app.get("/dashboard").with_cookies_from(&masuk).await.assert_ok();

    // Platform mengabarkan orang itu keluar: sesi mereka di sini berakhir.
    app.post("/api/sso-sas/backchannel-logout")
        .form([("logout_token", platform.logout_token("sub-sari"))])
        .await
        .assert_ok();
}`;
