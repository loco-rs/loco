use loco_rs::prelude::*;
use serde::{Deserialize, Serialize};

pub struct DownloadJob;

/// What `DownloadJob::perform_later` queues, as JSON. A model can be the
/// argument instead (`type Args = User;`): it is queued as its id and loaded
/// again before `perform` runs.
#[derive(FilteredDebug, Deserialize, Serialize)]
pub struct DownloadJobArgs {
    pub user_guid: String,
}

impl Job for DownloadJob {
    type Args = Json<DownloadJobArgs>;

    // Drop the `allow` once `perform` awaits something.
    #[allow(unknown_lints, clippy::unused_async_trait_impl)]
    async fn perform(_ctx: &AppContext, Json(_args): Json<DownloadJobArgs>) -> Result<()> {
        // TODO: Some actual work goes here...

        Ok(())
    }
}
