use loco_rs::{bgworker::BackgroundWorker, testing::prelude::*};
use orm_saas::{
    app::App,
    workers::downloader::{DownloadWorker, DownloadWorkerArgs},
};
use serial_test::serial;

#[tokio::test]
#[serial]
async fn can_perform_the_download_worker() {
    let boot = crate::support::boot_test().await.unwrap();

    // `perform_later` runs the worker inline under `ForegroundBlocking` (config/test.yaml).
    assert!(DownloadWorker::perform_later(
        &boot.app_context,
        DownloadWorkerArgs {
            user_guid: "11111111-1111-1111-1111-111111111111".to_string(),
        },
    )
    .await
    .is_ok());
}
