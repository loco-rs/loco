use lightweight::app::App;

use loco_rs::testing::prelude::*;

#[tokio::test]
async fn can_get_home() -> Result<()> {
    let app = boot_test::<App>().await?;
    let res = app.request.get("/api/pages/home").await;
    res.assert_status_ok();
    Ok(())
}

#[tokio::test]
async fn can_get_about() -> Result<()> {
    let app = boot_test::<App>().await?;
    let res = app.request.get("/api/pages/about").await;
    res.assert_status_ok();
    Ok(())
}
