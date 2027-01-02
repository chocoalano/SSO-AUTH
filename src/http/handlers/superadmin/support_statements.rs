//! What a person asks of a session's database, and what came back. The answer is read from where
//! the worker keeps it for a few minutes, and only by the person whose session it was.

use laravel::prelude::*;
use serde_json::{Value, json};

use crate::http::handlers::superadmin::support_sessions::{own, statement_row};
use crate::models::{SupportSession, SupportStatement, User};
use crate::tenancy::support::executor;

#[laravel::input]
#[validate(authenticated)]
pub struct Ask {
    #[validate(required.message("Tulis pernyataan SQL."), max_length(20000).message("Pernyataan terlalu panjang. Batasnya 8.000 karakter."))]
    pub sql: String,
}

pub async fn store(
    Authenticated(operator): Authenticated<User>,
    support_session: SupportSession,
    Valid(input): Valid<Ask>,
) -> laravel::Result<Redirect> {
    own(&support_session, &operator)?;
    executor::submit(&support_session, &operator, &input.sql).await?;

    Ok(Redirect::to(format!(
        "/superadmin/support-sessions/{}",
        support_session.id
    )))
}

/// The state of a statement, and its answer once it has one, for the page to poll.
pub async fn show(
    Authenticated(operator): Authenticated<User>,
    support_statement: SupportStatement,
) -> laravel::Result<Json<Value>> {
    let session = SupportSession::find_or_fail(support_statement.session_id).await?;
    own(&session, &operator)?;
    let mut body = statement_row(&support_statement);
    body["result"] = json!(executor::result(support_statement.id, &operator).await?);

    Ok(Json(body))
}
