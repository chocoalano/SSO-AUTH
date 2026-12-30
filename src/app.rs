use laravel::foundation::ApplicationBuilder;
use laravel::head::{Head, Icon, ImageType, OgImage, OgType, TwitterCard};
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
        .with_head(|head, config| {
            let name = &config.app.name;
            head.defaults(
                Head::new()
                    .application_name(name)
                    .meta("apple-mobile-web-app-title", name)
                    .icon(Icon::new("/favicon.ico").sizes("16x16 32x32 48x48"))
                    .icon(Icon::new("/favicon-16x16.png").mime(ImageType::Png).sizes("16x16"))
                    .icon(Icon::new("/favicon-32x32.png").mime(ImageType::Png).sizes("32x32"))
                    .icon(Icon::new("/favicon.svg").mime(ImageType::Svg))
                    .apple_touch_icon(Icon::new("/apple-touch-icon.png").sizes("180x180"))
                    .manifest("/site.webmanifest")
                    .og_type(OgType::Website)
                    .og_site_name(name)
                    .og_image(
                        OgImage::new("/brand/og-image.jpg")
                            .alt("Garuda hijau bertengger di atas kubus-kubus aplikasi yang saling terhubung")
                            .size(1200, 630),
                    )
                    .twitter_card(TwitterCard::SummaryLargeImage),
            );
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
        .with_errors(|errors, _| {
            // Where a refund goes. A form that didn't pass would leave it readable in the session.
            errors.dont_flash(["bank", "account_number", "account_holder"]);
        })
}

pub fn create() -> Application {
    configure().create()
}
