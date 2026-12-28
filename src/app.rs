use laravel::foundation::ApplicationBuilder;
use laravel::{Application, inertia, model};
use spatie_permission::{PermissionConfig, TeamRole, service_provider};

use crate::config::security::Security;
use crate::http::middleware::{HandleInertiaRequests, ensure_account_is_active};
use crate::models::User;
use crate::{routes, social, tenancy};

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_providers(|providers| {
            providers.add(service_provider::<User, TeamRole>());
        })
        // A role is held within one tenant.
        .with_config(|config, _| {
            config.section_mut::<PermissionConfig>().teams = true;
        })
        .with_services(|app| {
            app.instance(tenancy::migrator::TenantMigrations::bundled());
            app.social().extend("facebook", |_| social::Facebook);
        })
        .with_migrations(laravel::db::migrations!("database/migrations"))
        .with_schema(laravel::db::schema!("database/schema"))
        // Refuse to start rather than fail the first time a tenant's database is needed.
        .booted(|_| async {
            tenancy::credentials::runtime_password()?;
            laravel::Result::Ok(())
        })
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_routing(|routing, _| {
            routing
                .web(routes::web::routes)
                .api(routes::api::routes)
                .channels(routes::channels::routes)
                .health("/up");
        })
        .with_middleware(|middleware, config| {
            if let Some(proxies) = &config.section::<Security>().trusted_proxies {
                middleware.trust_proxies(proxies.split(',').map(str::trim).filter(|proxy| !proxy.is_empty()));
            }
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests))
                    .append(ensure_account_is_active);
            });
        })
}

pub fn create() -> Application {
    configure().create()
}
