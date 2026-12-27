use lightweight::app::App;

use loco_rs::testing::prelude::*;

#[tokio::test]
async fn can_get_pages() -> Result<()> {
    let app = boot_test::<App>().await?;
    let res = app.request.get("/api/pages").await;
    res.assert_status_ok();

    // you can assert content like this:
    // assert_eq!(res.text(), "content");
    Ok(())
}

#[tokio::test]
async fn can_call_home() -> Result<()> {
    let app = boot_test::<App>().await?;
    let res = app.request.get("/api/pages/home").await;
    res.assert_status_ok();
    Ok(())
}

#[tokio::test]
async fn can_call_about() -> Result<()> {
    let app = boot_test::<App>().await?;
    let res = app.request.get("/api/pages/about").await;
    res.assert_status_ok();
    Ok(())
}
