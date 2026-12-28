//! What the operator needs to know about the running system itself.

use laravel::cache;
use laravel::db::{self, col};
use laravel::time::{Dates, ToSpan};

const HEARTBEAT: &str = "platform:scheduler-heartbeat";

pub async fn heartbeat() -> laravel::Result<()> {
    cache::put(HEARTBEAT, laravel::now().timestamp().as_second(), 1.day()).await
}

/// Whether the scheduler has reported in the last few minutes.
pub async fn is_scheduler_running() -> laravel::Result<bool> {
    let seen: Option<i64> = cache::get(HEARTBEAT).await?;

    Ok(seen.is_some_and(|at| laravel::now().timestamp().as_second() - at < 300))
}

/// Jobs that gave up, and jobs nobody has picked up for ten minutes.
pub async fn queue_trouble() -> laravel::Result<(u64, u64)> {
    let failed = db::table("failed_jobs").count().await?;
    let stale = laravel::now().minus(10_i64.minutes()).timestamp();
    let waiting = db::table("jobs")
        .filter(col("reserved_at").is_null() & col("available_at").lt(stale))
        .count()
        .await?;

    Ok((failed, waiting))
}
