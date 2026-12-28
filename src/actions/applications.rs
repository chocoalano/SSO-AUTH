//! Telling applications what happened to an account people sign in to them with, and what it may
//! still open.

use laravel::http::client;
use laravel::model::create;
use laravel::str::{self, Uuid};
use laravel::time::{Dates, ToSpan};
use serde_json::{Value, json};

use crate::actions::{oauth, oidc, tenants};
use crate::jobs::{Notice, NotifyApplication};
use crate::models::{
    Membership, NotificationDelivery, OauthClient, OauthConnection, OauthToken, Tenant, TenantApplication, User,
};

/// Queues the notice for every application the user has ever signed in to and that listens for it.
pub async fn tell_connected(user: &User, notice: Notice) -> laravel::Result<()> {
    let connections = OauthConnection::query()
        .filter(OauthConnection::user_id.eq(user.id))
        .get()
        .await?;
    let ids = connections
        .iter()
        .map(|connection| connection.oauth_client_id)
        .collect();

    tell(ids, &user.public_id.to_string(), notice).await
}

/// For a change in what these people may open through a tenant: one application's, or every one the
/// tenant has. Whoever has no way in left is signed out as well, which any OpenID Connect library
/// understands.
pub async fn access_changed(tenant: &Tenant, user_ids: Vec<u64>, app_code: Option<&str>) -> laravel::Result<()> {
    if user_ids.is_empty() {
        return Ok(());
    }
    let codes: Vec<String> = match app_code {
        Some(code) => vec![code.to_owned()],
        None => {
            TenantApplication::query()
                .filter(TenantApplication::tenant_id.eq(tenant.id))
                .pluck(TenantApplication::app_code)
                .await?
        }
    };
    let clients = OauthClient::query()
        .filter(OauthClient::app_code.is_in(codes.into_iter().map(Some).collect::<Vec<_>>()))
        .get()
        .await?;
    let connections = OauthConnection::query()
        .filter(
            OauthConnection::user_id.is_in(user_ids)
                & OauthConnection::oauth_client_id.is_in(clients.iter().map(|client| client.id).collect::<Vec<_>>()),
        )
        .get()
        .await?;

    for connection in connections {
        let Some(client) = clients.iter().find(|client| client.id == connection.oauth_client_id) else {
            continue;
        };
        let Some(user) = User::find(connection.user_id).await? else {
            continue;
        };
        if !oauth::is_open_to(client, user.id).await? {
            oauth::revoke_for_client(user.id, client.id).await?;
        }
        tell(vec![client.id], &user.public_id.to_string(), Notice::AccessChanged).await?;
    }

    Ok(())
}

/// The same for everyone in the tenant.
pub async fn access_changed_for_members(tenant: &Tenant, app_code: Option<&str>) -> laravel::Result<()> {
    let members: Vec<Option<u64>> = Membership::query()
        .filter(Membership::tenant_id.eq(tenant.id))
        .pluck(Membership::user_id)
        .await?;

    access_changed(tenant, members.into_iter().flatten().collect(), app_code).await
}

/// Signs out whoever still holds tokens for an application they may no longer open. A subscription
/// running out happens at no particular moment, so this is run on a schedule.
pub async fn close_lost_access() -> laravel::Result<usize> {
    let clients = OauthClient::query()
        .filter(OauthClient::app_code.is_not_null())
        .get()
        .await?;
    let mut closed = 0;

    for client in clients {
        let mut holders: Vec<u64> = OauthToken::query()
            .filter(
                OauthToken::oauth_client_id.eq(client.id)
                    & OauthToken::revoked_at.is_null()
                    & OauthToken::refresh_expires_at.gt(laravel::now()),
            )
            .pluck(OauthToken::user_id)
            .await?;
        holders.sort_unstable();
        holders.dedup();

        for user_id in holders {
            if oauth::is_open_to(&client, user_id).await? {
                continue;
            }
            let Some(user) = User::find(user_id).await? else {
                continue;
            };
            oauth::revoke_for_client(user_id, client.id).await?;
            tell(vec![client.id], &user.public_id.to_string(), Notice::AccessChanged).await?;
            closed += 1;
        }
    }

    Ok(closed)
}

pub async fn tell(client_ids: Vec<u64>, subject: &str, notice: Notice) -> laravel::Result<()> {
    if client_ids.is_empty() {
        return Ok(());
    }
    let clients = OauthClient::query()
        .filter(OauthClient::id.is_in(client_ids))
        .get()
        .await?;

    for client in clients.iter().filter(|client| address_for(client, &notice).is_some()) {
        NotifyApplication {
            oauth_client_id: client.id,
            subject: subject.to_owned(),
            notice: notice.clone(),
        }
        .dispatch()
        .await?;
    }

    Ok(())
}

/// Sends the notice and writes down how it went. Anything but success is an error, which the queue
/// retries.
pub async fn deliver(oauth_client_id: u64, subject: &str, notice: &Notice) -> laravel::Result<()> {
    let Some(client) = OauthClient::find(oauth_client_id).await? else {
        return Ok(());
    };
    let Some(address) = address_for(&client, notice) else {
        return Ok(());
    };

    let outcome = send(&client, address, subject, notice).await;
    create!(NotificationDelivery {
        oauth_client_id: client.id,
        subject: subject,
        event: event_of(notice).0,
        delivered: outcome.is_ok(),
        error: outcome.as_ref().err().map(|error| shorten(&error.to_string(), 480)),
    })
    .await?;

    outcome
}

/// Signed at the moment of sending, so a retry never carries a stale statement.
async fn send(client: &OauthClient, address: &str, subject: &str, notice: &Notice) -> laravel::Result<()> {
    let now = laravel::now().timestamp().as_second();
    let (event, mut details) = event_of(notice);
    if *notice == Notice::AccessChanged {
        // Read now, so a late or reordered delivery can't bring old access back.
        details = json!({ "tenants": access_of(client, subject).await? });
    }
    let mut claims = json!({
        "iss": oidc::issuer(),
        "aud": client.client_id,
        "sub": subject,
        "iat": now,
        "jti": str::random(32),
    });
    claims["events"][event] = details;

    let response = if *notice == Notice::LoggedOut {
        // OpenID Connect Back-Channel Logout 1.0.
        claims["exp"] = json!(now + 120);
        let token = oidc::sign("logout+jwt", &claims).await?;

        client::post(address).form([("logout_token", token)]).await?
    } else {
        // A Security Event Token, pushed as RFC 8935 describes.
        let token = oidc::sign("secevent+jwt", &claims).await?;

        client::post(address).body(token, "application/secevent+jwt").await?
    };
    response.ensure_successful()?;

    Ok(())
}

/// The start of a message, short enough for a column.
pub fn shorten(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

/// A month of delivery history is enough to see what is wrong with a receiver.
pub async fn prune_deliveries() -> laravel::Result<()> {
    NotificationDelivery::query()
        .filter(NotificationDelivery::created_at.lt(laravel::now().minus(30_i64.days()).timestamp()))
        .delete()
        .await?;

    Ok(())
}

/// The tenants that let the person open this application now.
async fn access_of(client: &OauthClient, subject: &str) -> laravel::Result<Vec<Value>> {
    let Ok(public_id) = subject.parse::<Uuid>() else {
        return Ok(Vec::new());
    };
    let Some(user) = User::first_where(User::public_id.eq(public_id)).await? else {
        return Ok(Vec::new());
    };

    Ok(tenants::granting_to(client, user.id)
        .await?
        .into_iter()
        .map(|grant| {
            let mut listed = json!({ "id": grant.tenant.public_id, "role": grant.role, "app_role": grant.level });
            // A lapsed owner is listed for the billing page alone, which only these tell apart.
            if client.billing_page {
                listed["permissions"] = json!(grant.permissions);
            }
            listed
        })
        .collect())
}

fn address_for<'a>(client: &'a OauthClient, notice: &Notice) -> Option<&'a str> {
    match notice {
        Notice::LoggedOut => client.backchannel_logout_uri.as_deref(),
        _ => client.events_uri.as_deref(),
    }
}

fn event_of(notice: &Notice) -> (&'static str, Value) {
    match notice {
        Notice::LoggedOut => ("http://schemas.openid.net/event/backchannel-logout", json!({})),
        Notice::Updated { changed } => ("urn:esas:event:account-updated", json!({ "changed": changed })),
        Notice::Suspended => ("urn:esas:event:account-suspended", json!({})),
        Notice::Restored => ("urn:esas:event:account-restored", json!({})),
        Notice::Deleted => ("urn:esas:event:account-deleted", json!({})),
        Notice::AccessChanged => ("urn:esas:event:access-changed", json!({})),
        Notice::Ping => ("urn:esas:event:ping", json!({})),
    }
}
