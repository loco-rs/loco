use loco_rs::prelude::{Job, Json};
use loco_rs::testing::prelude::*;
use {{settings.module_name}}::{
    app::App,
    jobs::download_job::{DownloadJob, DownloadJobArgs},
};
use serial_test::serial;

#[tokio::test]
#[serial]
async fn test_download_job() {
    let boot = boot_test::<App>().await.unwrap();

    // The test config runs jobs inline (`ForegroundBlocking`), so this
    // returns once the job has run.
    let args = DownloadJobArgs {
        user_guid: "1".to_string(),
    };
    DownloadJob::perform_later(&boot.app_context, &Json(args))
        .await
        .unwrap();
}
