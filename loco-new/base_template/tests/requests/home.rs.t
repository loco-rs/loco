use {{settings.module_name}}::app::App;

use loco_rs::testing::prelude::*;

#[tokio::test]
async fn can_get_home() -> Result<()> {
    let app = boot_test::<App>().await?;

    let res = app.request.get("/api").await;

    res.assert_status_ok();
    res.assert_json(&serde_json::json!({
        "app_name": "loco",
        "support_email": "support@example.com"
    }));
    Ok(())
}
