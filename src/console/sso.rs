use laravel::console::{Console, command};
use laravel::time::Dates;

use crate::actions::{applications, oauth, oidc};
use crate::models::OauthClient;
use crate::support::catalog::Catalog;

/// Register an application that signs users in through this server.
#[command("sso:client")]
async fn register_client(
    /// The name shown to users.
    name: String,
    /// Where users return after signing in. Repeat for several.
    #[arg(long = "redirect", required = true)]
    redirects: Vec<String>,
    /// Where users return after signing out.
    #[arg(long)]
    logout_redirect: Option<String>,
    /// A browser or mobile app that can't keep a secret.
    #[arg(long)]
    public: bool,
    /// Only tenants that activated this application may sign in, such as `hrms`.
    #[arg(long)]
    app: Option<String>,
    /// Where the console's launcher opens the application.
    #[arg(long, requires = "app")]
    launch_url: Option<String>,
    /// Where to say that a user's session in this application should end.
    #[arg(long)]
    backchannel_logout: Option<String>,
    /// Where to say that an account changed, was suspended or was deleted.
    #[arg(long)]
    events_url: Option<String>,
    /// The application shows the tenant's billing itself.
    #[arg(long, requires = "app", conflicts_with = "public")]
    billing_page: bool,
    console: &mut Console,
) -> laravel::Result<()> {
    // Checked first, so a mistyped code doesn't leave an unrestricted client behind...
    if let Some(code) = &app
        && Catalog::load().await?.find(code).is_none()
    {
        console.error(format!("`{code}` tidak ada di katalog aplikasi."));

        return Err(laravel::abort(404));
    }
    if billing_page
        && let Some(code) = &app
        && let Err(refusal) = oauth::may_show_billing(Some(&code.to_uppercase()), !public).await
    {
        console.error(refusal.to_string());

        return Err(laravel::abort(422));
    }

    let (mut client, secret) = oauth::register_client(&name, &redirects, logout_redirect.as_deref(), !public).await?;

    if let Some(code) = &app {
        client = oauth::link_to_application(client, code, launch_url.as_deref()).await?;
    }

    if billing_page {
        client = oauth::set_billing_page(client, true).await?;
    }

    if backchannel_logout.is_some() || events_url.is_some() {
        client = oauth::set_notification_uris(client, backchannel_logout.as_deref(), events_url.as_deref()).await?;
    }

    console.line(format!("client_id={}", client.client_id));

    if let Some(secret) = secret {
        console.line(format!("client_secret={secret}"));
        console.info("Simpan secret sekarang, tidak akan ditampilkan lagi.");
    }

    Ok(())
}

/// Set where a registered application hears about its users. Leaving one out turns it off.
#[command("sso:listen")]
async fn listen(
    client_id: String,
    #[arg(long)] backchannel_logout: Option<String>,
    #[arg(long)] events_url: Option<String>,
    console: &mut Console,
) -> laravel::Result<u8> {
    let Some(client) = OauthClient::first_where(OauthClient::client_id.eq(&client_id)).await? else {
        console.error(format!("Tidak ada aplikasi dengan client_id {client_id}."));

        return Ok(1);
    };

    oauth::set_notification_uris(client, backchannel_logout.as_deref(), events_url.as_deref()).await?;
    console.success("Alamat pemberitahuan disimpan.");

    Ok(0)
}

/// Give an application a new client secret. The old one keeps working for a day.
#[command("sso:rotate-secret")]
async fn rotate_secret(
    client_id: String,
    /// The old secret leaked: stop it now and sign the application's users out.
    #[arg(long)]
    revoke_old: bool,
    console: &mut Console,
) -> laravel::Result<u8> {
    let client = OauthClient::first_where(OauthClient::client_id.eq(&client_id)).await?;
    let Some(client) = client.filter(|client| client.secret_hash.is_some()) else {
        console.error(format!("Tidak ada aplikasi ber-secret dengan client_id {client_id}."));

        return Ok(1);
    };

    let secret = oauth::rotate_secret(client, revoke_old).await?;
    console.line(format!("client_secret={secret}"));
    console.info(if revoke_old {
        "Secret lama dan semua token aplikasi ini sudah dicabut."
    } else {
        "Secret lama masih berlaku 24 jam. Ganti di aplikasi sebelum itu."
    });

    Ok(0)
}

/// List registered applications.
#[command("sso:clients")]
async fn list_clients(console: &mut Console) -> laravel::Result<()> {
    let clients = OauthClient::query().order_by(OauthClient::id.asc()).get().await?;

    for client in clients {
        let secret = match &client.secret_hash {
            Some(_) => format!(
                "secret sejak {}",
                client.secret_rotated_at.unwrap_or(client.created_at).format("%Y-%m-%d")
            ),
            None => "tanpa secret".to_owned(),
        };
        console.line(format!("{}  {}  ({secret})", client.client_id, client.name));
    }

    Ok(())
}

/// Sign what applications receive with a new key.
#[command("sso:rotate-key")]
async fn rotate_key(
    /// The old key leaked: stop publishing it at once instead of after a day.
    #[arg(long)]
    revoke_old: bool,
    console: &mut Console,
) -> laravel::Result<()> {
    let key = oidc::rotate_key(revoke_old).await?;
    console.success(format!("Kunci tanda tangan baru: {}", key.kid));

    Ok(())
}

/// Sign out whoever may no longer open an application they hold tokens for.
#[command("sso:close-access")]
async fn close_access(console: &mut Console) -> laravel::Result<()> {
    let closed = applications::close_lost_access().await?;
    console.success(format!("{closed} akses ditutup."));

    Ok(())
}

/// Delete authorization codes and tokens that have expired, and replaced signing keys.
#[command("sso:prune")]
async fn prune(console: &mut Console) -> laravel::Result<()> {
    oauth::prune_expired().await?;
    oidc::prune_keys().await?;
    applications::prune_deliveries().await?;
    console.success("Kode dan token kedaluwarsa sudah dihapus.");

    Ok(())
}
