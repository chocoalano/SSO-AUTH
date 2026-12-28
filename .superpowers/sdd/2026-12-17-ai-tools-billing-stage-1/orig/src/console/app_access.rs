use laravel::console::{Console, command};
use laravel::time::Timestamp;

use crate::actions::app_grants;
use crate::models::OauthClient;

/// Tell owners and admins what applications did to people's access.
#[command("app-access:report")]
async fn report() -> laravel::Result<()> {
    app_grants::report().await
}

/// Withdraw what an application gave since a moment, when its secret or its server was taken.
#[command("app-access:revoke")]
async fn revoke(
    client_id: String,
    /// An RFC 3339 time, such as 2026-12-11T08:00:00+07:00.
    #[arg(long)]
    since: String,
    /// Only say what would be withdrawn.
    #[arg(long)]
    dry_run: bool,
    console: &mut Console,
) -> laravel::Result<u8> {
    let Some(client) = OauthClient::first_where(OauthClient::client_id.eq(&client_id)).await? else {
        console.error(format!("Tidak ada aplikasi dengan client_id {client_id}."));

        return Ok(1);
    };
    let Ok(since) = since.parse::<Timestamp>() else {
        console.error(format!("`{since}` bukan waktu RFC 3339."));

        return Ok(1);
    };

    let lines = app_grants::withdraw_since(&client, since, dry_run).await?;
    for line in &lines {
        console.line(line);
    }
    console.info(if dry_run {
        format!("{} orang akan terdampak. Belum ada yang diubah.", lines.len())
    } else {
        format!("{} orang terdampak.", lines.len())
    });

    Ok(0)
}
