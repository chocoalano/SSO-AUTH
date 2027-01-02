mod admins;
mod app_access;
mod billing;
mod inspire;
mod panda;
mod platform;
mod sso;
mod support;
mod tenants;
mod users;

use laravel::schedule::{self, Schedule};

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.command("inspire").hourly();
    schedule.command("tenants:provision").hourly();
    schedule.command("app-access:report").hourly();
    schedule.command("tenants:backup").daily();
    schedule.command("sso:prune").daily();
    schedule.command("sso:close-access").hourly();
    schedule.command("panda:sync-orders").hourly();
    // Eight in the morning in Jakarta.
    schedule.command("panda:remind").daily_at("01:00");
    schedule.command("platform:heartbeat").every_minute();
    schedule.command("support:expire-sessions").every_minute();
    // Half past eight in the morning in Jakarta.
    schedule.command("support:digest").daily_at("01:30");
}
