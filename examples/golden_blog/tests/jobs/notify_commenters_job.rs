use blog::{app::App, jobs::notify_commenters_job::NotifyCommentersJob, models::post::Post};
use loco_rs::testing::prelude::*;

#[tokio::test]
async fn each_commenter_gets_a_mail() -> loco_rs::Result<()> {
    let app = boot_test::<App>().await?;
    let post = app.fixture::<Post>("hello").await?;

    app.scope(NotifyCommentersJob::perform_later(&app.ctx, &post))
        .await?;
    app.perform_enqueued_jobs().await?;

    let mails = app.deliveries().messages;
    assert_eq!(mails.len(), 1);
    assert!(mails[0].contains("To: bob@example.com"), "{}", mails[0]);
    Ok(())
}
