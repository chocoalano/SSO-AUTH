use laravel::db::col;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::{Dates, ToSpan};
use laravel::validation::invalid;
use serde_json::{Value, json};

use crate::actions::{oauth, oidc};
use crate::http::handlers::superadmin::{deliveries_per_day, event_rows, shell, tally};
use crate::models::{AuditEvent, NotificationDelivery, OauthClient, OauthConnection, OauthToken, User};
use crate::support::catalog::Catalog;

/// The session entry carrying a new secret to the one page that shows it.
pub const SECRET: &str = "client_secret";

#[laravel::input]
#[validate(authenticated)]
pub struct ClientForm {
    #[validate(
        required.message("Nama aplikasi wajib diisi."),
        max_length(255).message("Nama paling banyak :max karakter.")
    )]
    name: String,
    /// One address per line.
    redirect_uris: Option<String>,
    post_logout_redirect_uri: Option<String>,
    /// Only read when registering: it decides whether there is a secret at all.
    confidential: Option<bool>,
    app_code: Option<String>,
    launch_url: Option<String>,
    backchannel_logout_uri: Option<String>,
    events_uri: Option<String>,
    billing_page: Option<bool>,
    #[validate(
        required.message("Tulis alasannya."),
        min_length(5).message("Alasan paling sedikit :min karakter."),
        max_length(255).message("Alasan paling banyak :max karakter.")
    )]
    reason: String,
}

impl ClientForm {
    /// The addresses, each one safe to send people or notices to. Only a client without a secret
    /// may send people back to a scheme of its own.
    async fn settings(&self, confidential: bool) -> laravel::Result<oauth::Settings> {
        const UNSAFE: &str = "Pakai alamat https (http hanya untuk localhost) tanpa tanda #.";
        const UNSAFE_RETURN: &str = "Pakai alamat https (http hanya untuk localhost) tanpa tanda #. Aplikasi \
                                     tanpa secret juga boleh memakai skemanya sendiri, misalnya \
                                     com.contoh.aplikasi://callback.";
        let filled = |value: &Option<String>| {
            value
                .as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_owned)
        };

        let redirect_uris: Vec<String> = self
            .redirect_uris
            .as_deref()
            .unwrap_or_default()
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_owned)
            .collect();
        if redirect_uris.is_empty() {
            invalid!(redirect_uris => "Isi minimal satu alamat kembali.");
        }
        if !redirect_uris.iter().all(|uri| oauth::may_return_to(uri, confidential)) {
            invalid!(redirect_uris => UNSAFE_RETURN);
        }

        let post_logout_redirect_uri = filled(&self.post_logout_redirect_uri);
        let launch_url = filled(&self.launch_url);
        let backchannel_logout_uri = filled(&self.backchannel_logout_uri);
        let events_uri = filled(&self.events_uri);
        let is_unsafe = |uri: &Option<String>| uri.as_deref().is_some_and(|uri| !oauth::is_safe_redirect_uri(uri));
        if post_logout_redirect_uri
            .as_deref()
            .is_some_and(|uri| !oauth::may_return_to(uri, confidential))
        {
            invalid!(post_logout_redirect_uri => UNSAFE_RETURN);
        }
        if is_unsafe(&launch_url) {
            invalid!(launch_url => UNSAFE);
        }
        if is_unsafe(&backchannel_logout_uri) {
            invalid!(backchannel_logout_uri => UNSAFE);
        }
        if is_unsafe(&events_uri) {
            invalid!(events_uri => UNSAFE);
        }

        let app_code = match filled(&self.app_code) {
            Some(code) => match Catalog::load().await?.find(&code) {
                Some(app) => Some(app.code.clone()),
                None => invalid!(app_code => "Aplikasi ini tidak ada di katalog."),
            },
            None => None,
        };
        let billing_page = self.billing_page.unwrap_or(false);
        if billing_page {
            oauth::may_show_billing(app_code.as_deref(), confidential).await?;
        }

        Ok(oauth::Settings {
            name: self.name.clone(),
            redirect_uris,
            post_logout_redirect_uri,
            // The launcher only lists applications of the catalog.
            launch_url: launch_url.filter(|_| app_code.is_some()),
            app_code,
            backchannel_logout_uri,
            events_uri,
            billing_page,
        })
    }
}

/// How a client is named in the audit trail, which keeps its identifier through a rename.
pub fn described(client: &OauthClient) -> String {
    format!("{} · {}", client.name, client.client_id)
}

async fn applications() -> laravel::Result<Vec<Value>> {
    Ok(Catalog::load()
        .await?
        .all()
        .iter()
        .map(|app| json!({ "code": app.code, "area": app.area }))
        .collect())
}

pub async fn index(Authenticated(admin): Authenticated<User>, session: Session) -> laravel::Result<Page> {
    let clients = OauthClient::query().order_by(OauthClient::id.desc()).get().await?;
    let people: Vec<u64> = OauthConnection::query().pluck(OauthConnection::oauth_client_id).await?;
    let tokens: Vec<u64> = OauthToken::query()
        .filter(OauthToken::revoked_at.is_null() & OauthToken::refresh_expires_at.gt(laravel::now()))
        .pluck(OauthToken::oauth_client_id)
        .await?;
    let failed: Vec<u64> = NotificationDelivery::query()
        .filter(
            NotificationDelivery::delivered.eq(false)
                & NotificationDelivery::created_at.gt(laravel::now().minus(7_i64.days()).timestamp()),
        )
        .pluck(NotificationDelivery::oauth_client_id)
        .await?;
    let (people, tokens, failed) = (tally(people), tally(tokens), tally(failed));

    let clients: Vec<Value> = clients
        .iter()
        .map(|client| {
            json!({
                "id": client.id,
                "clientId": client.client_id,
                "name": client.name,
                "appCode": client.app_code,
                "public": client.secret_hash.is_none(),
                "disabled": client.disabled_at.is_some(),
                "listens": client.backchannel_logout_uri.is_some() || client.events_uri.is_some(),
                "people": people.get(&client.id).copied().unwrap_or_default(),
                "sessions": tokens.get(&client.id).copied().unwrap_or_default(),
                "failed": failed.get(&client.id).copied().unwrap_or_default(),
                "createdAt": client.created_at,
            })
        })
        .collect();

    Ok(inertia::render(
        "superadmin/Clients",
        props! {
            admin => shell(&admin, &session),
            clients => clients,
            applications => applications().await?,
        },
    ))
}

pub async fn store(
    Authenticated(admin): Authenticated<User>,
    Valid(form): Valid<ClientForm>,
) -> laravel::Result<Redirect> {
    let confidential = form.confidential.unwrap_or(true);
    let settings = form.settings(confidential).await?;
    let (client, secret) = oauth::register_client(
        &settings.name,
        &settings.redirect_uris,
        settings.post_logout_redirect_uri.as_deref(),
        confidential,
    )
    .await?;
    let client = oauth::update_client(client, settings).await?;
    AuditEvent::record_admin(
        &admin,
        None,
        "admin_client_registered",
        described(&client),
        &form.reason,
    )
    .await?;

    let page = Redirect::to(format!("/superadmin/clients/{}", client.id))
        .with("status", format!("{} terdaftar.", client.name));

    Ok(match secret {
        Some(secret) => page.with(SECRET, secret),
        None => page,
    })
}

pub async fn show(
    Authenticated(admin): Authenticated<User>,
    session: Session,
    oauth_client: OauthClient,
) -> laravel::Result<Page> {
    let client = oauth_client;
    let since = (laravel::now().minus(14_i64.days())).timestamp();
    let week = laravel::now().minus(7_i64.days()).timestamp();
    let people = OauthConnection::query()
        .filter(OauthConnection::oauth_client_id.eq(client.id))
        .count()
        .await?;
    let sessions = OauthToken::query()
        .filter(
            OauthToken::oauth_client_id.eq(client.id)
                & OauthToken::revoked_at.is_null()
                & OauthToken::refresh_expires_at.gt(laravel::now()),
        )
        .count()
        .await?;
    let of_week = NotificationDelivery::query()
        .filter(NotificationDelivery::oauth_client_id.eq(client.id) & NotificationDelivery::created_at.gt(week))
        .pluck(NotificationDelivery::delivered)
        .await?;
    let delivered = of_week.iter().filter(|ok| **ok).count();
    let deliveries: Vec<Value> = NotificationDelivery::query()
        .filter(NotificationDelivery::oauth_client_id.eq(client.id))
        .order_by(NotificationDelivery::id.desc())
        .limit(20)
        .get()
        .await?
        .into_iter()
        .map(|delivery| {
            json!({
                "id": delivery.id,
                "event": delivery.event,
                "delivered": delivery.delivered,
                "error": delivery.error,
                "subject": delivery.subject,
                "at": delivery.created_at,
            })
        })
        .collect();
    let history = AuditEvent::query()
        .filter(col("action").like("admin_client_%") & col("target").like(format!("%{}", client.client_id)))
        .order_by(AuditEvent::id.desc())
        .limit(10)
        .get()
        .await?;
    let issuer = oidc::issuer();

    Ok(inertia::render(
        "superadmin/Client",
        props! {
            admin => shell(&admin, &session),
            client => json!({
                "id": client.id,
                "clientId": client.client_id,
                "name": client.name,
                "public": client.secret_hash.is_none(),
                "appCode": client.app_code,
                "redirectUris": client.redirect_uris.lines().collect::<Vec<_>>(),
                "postLogoutRedirectUri": client.post_logout_redirect_uri,
                "launchUrl": client.launch_url,
                "backchannelLogoutUri": client.backchannel_logout_uri,
                "eventsUri": client.events_uri,
                "billingPage": client.billing_page,
                "disabledAt": client.disabled_at,
                "createdAt": client.created_at,
                "secretRotatedAt": client.secret_rotated_at,
                "previousSecretExpiresAt": client.previous_secret_expires_at,
            }),
            stats => json!({
                "people": people,
                "sessions": sessions,
                "delivered": delivered,
                "failed": of_week.len() - delivered,
            }),
            deliveries => deliveries,
            trend => deliveries_per_day(Some(client.id), since).await?,
            history => event_rows(&history).await?,
            applications => applications().await?,
            discovery => format!("{issuer}/.well-known/openid-configuration"),
            issuer => issuer,
            // Flashed by whoever just made it; nothing can read it again.
            secret => session.get::<String>(SECRET),
        },
    ))
}

pub async fn update(
    Authenticated(admin): Authenticated<User>,
    oauth_client: OauthClient,
    Valid(form): Valid<ClientForm>,
) -> laravel::Result<Redirect> {
    // What the client is was settled when it was registered; the edit form does not say.
    let settings = form.settings(oauth_client.secret_hash.is_some()).await?;
    let client = oauth::update_client(oauth_client, settings).await?;
    AuditEvent::record_admin(&admin, None, "admin_client_changed", described(&client), &form.reason).await?;

    Ok(Redirect::back().with("status", "Perubahan disimpan."))
}
