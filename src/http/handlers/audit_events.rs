use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::http::handlers::tenants::shell;
use crate::models::{AuditEvent, Tenant, TenantPolicy, User};

pub async fn index(Authenticated(user): Authenticated<User>, tenant: Tenant) -> laravel::Result<Page> {
    user.authorize(TenantPolicy::manage, &tenant).await?;
    let events = recent(&tenant, 100).await?;

    Ok(inertia::render(
        "console/Audit",
        props! {
            console => shell(&user, Some(&tenant)).await?,
            events => events,
        },
    ))
}

/// The tenant's latest changes, newest first. Only managers may be shown them.
pub async fn recent(tenant: &Tenant, limit: u64) -> laravel::Result<Vec<Value>> {
    Ok(AuditEvent::query()
        .with(AuditEvent::user)
        .filter(AuditEvent::tenant_id.eq(tenant.id))
        .order_by(AuditEvent::id.desc())
        .limit(limit)
        .get()
        .await?
        .into_iter()
        .map(|event| {
            json!({
                "id": event.id,
                "actor": if event.action.starts_with("admin_") {
                    Some("Pengelola platform".to_owned())
                } else {
                    event.user.as_ref().map(|actor| actor.name.clone())
                },
                "action": event.action,
                "target": event.target,
                "at": event.created_at,
            })
        })
        .collect())
}
