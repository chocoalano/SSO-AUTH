use laravel::queue::{Queueable, job};

use crate::tenancy::support::changes;

/// Rehearses a proposed change. On the `support` queue, so that only that worker needs the write
/// login's address.
#[derive(Queueable)]
pub struct DryRunChange {
    pub request_id: u64,
}

#[job(queue = "support")]
impl DryRunChange {
    pub async fn handle(self) -> laravel::Result<()> {
        changes::dry_run(self.request_id).await
    }
}
