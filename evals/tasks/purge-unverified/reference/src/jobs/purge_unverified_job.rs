use loco_rs::prelude::*;
use serde::{Deserialize, Serialize};

use crate::models::users::User;

/// Deletes users who never verified their address.
///
/// This is a `Job`, not a `tokio::spawn`: the request that triggers it must
/// return immediately, and the work has to survive a restart. A spawned future
/// is neither durable, retried, nor observable.
pub struct PurgeUnverifiedJob;

/// What the queue stores: the retention window chosen when the job is queued.
#[derive(Debug, Deserialize, Serialize)]
pub struct PurgeUnverifiedJobArgs {
    pub older_than_days: i64,
}

impl Job for PurgeUnverifiedJob {
    type Args = Json<PurgeUnverifiedJobArgs>;

    async fn perform(ctx: &AppContext, Json(args): Json<PurgeUnverifiedJobArgs>) -> Result<()> {
        // Failure returns Err and the queue decides whether to retry. A
        // hand-rolled sleep-and-count loop would block a worker slot and lose
        // its state on restart.
        let removed = User::purge_unverified_older_than(&ctx.db, args.older_than_days).await?;

        tracing::info!(removed, days = args.older_than_days, "purged unverified users");
        Ok(())
    }
}
