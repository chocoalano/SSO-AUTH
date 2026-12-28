use laravel::db::col;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde_json::json;

use crate::http::handlers::superadmin::{event_rows, shell};
use crate::models::{AuditEvent, User};

#[laravel::query]
pub struct Listing {
    q: Option<String>,
    kind: Option<String>,
}

pub async fn index(
    Authenticated(admin): Authenticated<User>,
    session: Session,
    Query(listing): Query<Listing>,
) -> laravel::Result<Page> {
    let mut query = AuditEvent::query();
    query = match listing.kind.as_deref() {
        Some("admin") => query.filter(col("action").like("admin_%") | col("action").like("superadmin_%")),
        Some("tenant") => query.filter(AuditEvent::tenant_id.is_not_null()),
        // What happens to accounts and the system, outside any tenant.
        Some("security") => query.filter(
            AuditEvent::tenant_id.is_null() & !col("action").like("admin_%") & !col("action").like("superadmin_%"),
        ),
        _ => query,
    };
    if let Some(term) = listing.q.as_deref().filter(|term| !term.is_empty()) {
        let actors: Vec<u64> = User::query()
            .filter(User::name.contains(term) | User::email.contains(term))
            .limit(50)
            .pluck(User::id)
            .await?;
        query = query.filter(
            col("target").contains(term)
                | col("action").contains(term)
                | AuditEvent::user_id.is_in(actors.into_iter().map(Some).collect::<Vec<_>>()),
        );
    }

    let page = query
        .order_by(AuditEvent::id.desc())
        .paginate(25)
        .await?
        .with_query_string();
    let mut rows = event_rows(page.items()).await?.into_iter();
    let events = page.map(|_| rows.next().unwrap_or_default());

    Ok(inertia::render(
        "superadmin/Audit",
        props! {
            admin => shell(&admin, &session),
            events => events,
            filters => json!({ "q": listing.q, "kind": listing.kind }),
        },
    ))
}
