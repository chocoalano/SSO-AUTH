use laravel::queue::{Queueable, job};

use crate::models::{SupportEventKind, SupportSession};
use crate::tenancy::support::{executor, session};

/// Runs on its own queue, so only that worker needs the support logins' addresses.
#[derive(Queueable)]
pub struct RunSupportStatement {
    pub statement_id: u64,
}

#[job(queue = "support")]
impl RunSupportStatement {
    pub async fn handle(self) -> laravel::Result<()> {
        executor::run(self.statement_id).await
    }
}

/// Writes what happened to a session in the tenant's own database, which only this queue's worker
/// can reach.
#[derive(Queueable)]
pub struct RecordSupportEvent {
    pub session_id: u64,
    pub kind: SupportEventKind,
}

impl RecordSupportEvent {
    pub fn opened(session: &SupportSession) -> Self {
        Self::of(session, SupportEventKind::Opened)
    }

    pub fn of(session: &SupportSession, kind: SupportEventKind) -> Self {
        Self {
            session_id: session.id,
            kind,
        }
    }
}

#[job(queue = "support")]
impl RecordSupportEvent {
    pub async fn handle(self) -> laravel::Result<()> {
        let session = SupportSession::find_or_fail(self.session_id).await?;

        session::record(&session, self.kind).await
    }
}
