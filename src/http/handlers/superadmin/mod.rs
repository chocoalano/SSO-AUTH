//! The platform operator's pages. Every route is behind `ensure_superadmin`, and every change also
//! behind `confirm_superadmin_changes`, except showing a license key, which is stricter.

pub mod application_prices;
pub mod application_retirements;
pub mod applications;
pub mod audit_events;
pub mod billing;
pub mod client_secrets;
pub mod client_suspensions;
pub mod client_test_notices;
pub mod client_tokens;
pub mod clients;
pub mod overview;
pub mod package;
pub mod panda_license_extensions;
pub mod panda_license_key_reveals;
pub mod panda_license_keys;
pub mod panda_license_revocations;
pub mod panda_licenses;
pub mod panda_order_reviews;
pub mod panda_refund_completions;
pub mod panda_refund_processings;
pub mod panda_refund_rejections;
pub mod search;
pub mod security;
pub mod signing_keys;
pub mod support_change_decisions;
pub mod support_changes;
pub mod support_operation_approval_decisions;
pub mod support_operation_approval_runs;
pub mod support_operation_approvals;
pub mod support_operations;
pub mod support_sessions;
pub mod support_statements;
pub mod tenant_provisionings;
pub mod tenant_suspensions;
pub mod tenants;
pub mod user_securings;
pub mod user_suspensions;
pub mod user_two_factors;
pub mod users;

use std::collections::BTreeMap;

use laravel::db::{self, col};
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::invalid;
use serde::Serialize;
use serde_json::{Value, json};

use crate::http::middleware::has_fresh_proof;
use crate::models::{AuditEvent, Tenant, User};

/// Why, kept with every change.
#[laravel::input]
#[validate(authenticated)]
pub struct Justification {
    #[validate(
        required.message("Tulis alasannya."),
        min_length(5).message("Alasan paling sedikit :min karakter."),
        max_length(255).message("Alasan paling banyak :max karakter.")
    )]
    pub reason: String,
}

/// What every page of the panel needs.
pub fn shell(admin: &User, session: &Session) -> Value {
    json!({
        "user": { "name": admin.name, "email": admin.email },
        // Whether a change would be accepted without asking for a code.
        "confirmed": has_fresh_proof(session, admin),
        "now": laravel::now().timestamp().as_second(),
    })
}

/// Another operator's account is not for the panel: a stolen session could lock them out.
pub fn protect(target: &User) -> laravel::Result<()> {
    if target.is_superadmin() {
        invalid!(user => "Akun superadmin hanya diubah lewat terminal. Cabut dulu statusnya dengan admins:revoke.");
    }

    Ok(())
}

/// Audit events as the pages list them, with who did it and where.
pub async fn event_rows(events: &[AuditEvent]) -> laravel::Result<Vec<Value>> {
    let actors: Vec<u64> = events.iter().filter_map(|event| event.user_id).collect();
    let tenants: Vec<u64> = events.iter().filter_map(|event| event.tenant_id).collect();
    let actors = User::query().filter(User::id.is_in(actors)).get().await?;
    let tenants = Tenant::query().filter(Tenant::id.is_in(tenants)).get().await?;

    Ok(events
        .iter()
        .map(|event| {
            let actor = actors.iter().find(|user| Some(user.id) == event.user_id);
            let tenant = tenants.iter().find(|tenant| Some(tenant.id) == event.tenant_id);

            json!({
                "id": event.id,
                "actor": actor.map(|user| user.name.clone()),
                "actorEmail": actor.map(|user| user.email.clone()),
                "action": event.action,
                "target": event.target,
                "tenant": tenant.map(|tenant| json!({ "name": tenant.name, "slug": tenant.slug })),
                "reason": event.reason,
                "ip": event.ip_address,
                "at": event.created_at,
            })
        })
        .collect())
}

#[derive(db::FromRow, Serialize)]
pub struct DayCount {
    pub day: String,
    pub count: i64,
}

/// How many of one kind of audit event happened each day since `since`.
pub async fn events_per_day(action: &str, since: Timestamp) -> laravel::Result<Vec<DayCount>> {
    db::table("audit_events")
        .select((
            db::raw!("to_char(created_at + interval '7 hours', 'YYYY-MM-DD')").alias("day"),
            col("*").count().alias("count"),
        ))
        .filter(col("action").eq(action) & col("created_at").ge(since))
        .group_by([db::raw!("to_char(created_at + interval '7 hours', 'YYYY-MM-DD')")])
        .get::<DayCount>()
        .await
}

#[derive(db::FromRow, Serialize)]
pub struct DeliveryDay {
    pub day: String,
    pub delivered: i64,
    pub failed: i64,
}

/// Notices per day that arrived and that did not, for one application or all of them.
pub async fn deliveries_per_day(client: Option<u64>, since: Timestamp) -> laravel::Result<Vec<DeliveryDay>> {
    let mut query = db::table("notification_deliveries").filter(col("created_at").ge(since));
    if let Some(client) = client {
        query = query.filter(col("oauth_client_id").eq(client));
    }

    query
        .select((
            db::raw!("to_char(created_at + interval '7 hours', 'YYYY-MM-DD')").alias("day"),
            db::raw!("count(*) filter (where delivered)").alias("delivered"),
            db::raw!("count(*) filter (where not delivered)").alias("failed"),
        ))
        .group_by([db::raw!("to_char(created_at + interval '7 hours', 'YYYY-MM-DD')")])
        .get::<DeliveryDay>()
        .await
}

/// How many rows share each value of one column.
pub fn tally<K: Ord>(keys: impl IntoIterator<Item = K>) -> BTreeMap<K, usize> {
    let mut counts = BTreeMap::new();
    for key in keys {
        *counts.entry(key).or_insert(0) += 1;
    }

    counts
}
