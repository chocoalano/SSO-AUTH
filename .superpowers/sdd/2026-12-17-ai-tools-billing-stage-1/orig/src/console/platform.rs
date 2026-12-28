use laravel::console::command;

use crate::actions::platform;

/// Record that the scheduler is running, for the superadmin overview.
#[command("platform:heartbeat")]
async fn heartbeat() -> laravel::Result<()> {
    platform::heartbeat().await
}
