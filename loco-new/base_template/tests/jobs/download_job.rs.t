use {{settings.module_name}}::{
    app::App,
    jobs::download_job::{DownloadJob, DownloadJobArgs},
};

use loco_rs::testing::prelude::*;

#[tokio::test]
async fn test_download_job() -> Result<()> {
    let app = boot_test::<App>().await?;
    let args = DownloadJobArgs {
        user_guid: "1".to_string(),
    };

    let args = Json(args);
    let queued = DownloadJob::perform_later(&app.ctx, &args);
    app.scope(queued).await?;
    // Nothing is left to run when the test config runs jobs inline.
    app.perform_enqueued_jobs().await?;

    app.assert_performed_jobs(1);
    Ok(())
}
