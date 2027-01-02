use laravel::queue::{Queueable, job};

use crate::tenancy::support::changes;

/// Carries out an approved change, if the result is what was previewed. A job delivered twice
/// carries it out once.
#[derive(Queueable)]
pub struct ExecuteChange {
    pub request_id: u64,
}

#[job(queue = "support")]
impl ExecuteChange {
    pub async fn handle(self) -> laravel::Result<()> {
        changes::execute(self.request_id).await
    }
}
