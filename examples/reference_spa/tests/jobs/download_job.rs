use loco_rs::prelude::{Job, Json};
use loco_rs::testing::prelude::*;
use reference_spa::{
    app::App,
    jobs::download_job::{DownloadJob, DownloadJobArgs},
};

#[tokio::test]
async fn can_perform_the_download_job() {
    let app = boot_test::<App>().await.unwrap();

    // The test config runs jobs inline (`ForegroundBlocking`).
    let args = DownloadJobArgs {
        user_guid: "11111111-1111-1111-1111-111111111111".to_string(),
    };
    DownloadJob::perform_later(&app.ctx, &Json(args))
        .await
        .unwrap();

    app.assert_performed_jobs(1);
}
