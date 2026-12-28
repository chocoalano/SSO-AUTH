use laravel::queue::{Queueable, job};
use serde::{Deserialize, Serialize};

use crate::actions::applications;

/// What happened to an account.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Notice {
    /// Its tokens for the application were revoked, so the application's own session should end.
    LoggedOut,
    Updated {
        changed: Vec<String>,
    },
    Suspended,
    Restored,
    Deleted,
    /// Which tenants let the person open the application, or at what level, changed.
    AccessChanged,
    /// Nothing happened; the operator is checking that the application hears.
    Ping,
}

#[derive(Queueable)]
pub struct NotifyApplication {
    pub oauth_client_id: u64,
    /// The user's `sub`. The account may be gone by the time this runs.
    pub subject: String,
    pub notice: Notice,
}

#[job(tries = 5, backoff = [10.seconds(), 1.minutes(), 5.minutes(), 30.minutes()], timeout = 30.seconds())]
impl NotifyApplication {
    pub async fn handle(self) -> laravel::Result<()> {
        applications::deliver(self.oauth_client_id, &self.subject, &self.notice).await
    }
}
