use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::invalid;

use crate::actions::applications;
use crate::http::handlers::superadmin::Justification;
use crate::http::handlers::superadmin::clients::described;
use crate::jobs::Notice;
use crate::models::{AuditEvent, OauthClient, User};

/// Sends a notice that changes nothing, now rather than through the queue, to see the answer.
pub async fn store(
    Authenticated(admin): Authenticated<User>,
    oauth_client: OauthClient,
    Valid(why): Valid<Justification>,
) -> laravel::Result<Redirect> {
    if oauth_client.events_uri.is_none() {
        invalid!(notice => "Isi dulu alamat pemberitahuan akun untuk mengujinya.");
    }

    let target = described(&oauth_client);
    AuditEvent::record_admin(&admin, None, "admin_client_tested", target, &why.reason).await?;
    let nobody = Uuid::nil().to_string();
    if let Err(error) = applications::deliver(oauth_client.id, &nobody, &Notice::Ping).await {
        invalid!(notice => format!("Aplikasi tidak menjawab dengan benar: {}", applications::shorten(&error.to_string(), 200)));
    }

    Ok(Redirect::back().with("status", "Aplikasi menerima pemberitahuan uji."))
}
