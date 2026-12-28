use laravel::queue::{Queueable, job};

use crate::tenancy::provisioner;

/// Runs on its own queue, so only that worker needs the provisioner's credentials.
#[derive(Queueable)]
pub struct ProvisionTenant {
    pub tenant_id: u64,
}

#[job(queue = "provisioning")]
impl ProvisionTenant {
    pub async fn handle(self) -> laravel::Result<()> {
        provisioner::reconcile(self.tenant_id).await
    }
}
