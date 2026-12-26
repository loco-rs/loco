use {{settings.module_name}}::app::App;

use loco_rs::testing::prelude::*;

#[tokio::test]
async fn can_get_home() -> Result<()> {
    let app = boot_test::<App>().await?;

    let res = app.request.get("{% if settings.auth %}/{% else %}/api{% endif %}").await;

    res.assert_status_ok();
    res.assert_json(&serde_json::json!({
        "app_name": "loco",
        "support_email": "support@example.com"
    }));
    Ok(())
}
{%- if not settings.auth and not settings.asset %}

#[tokio::test]
async fn the_root_answers() -> Result<()> {
    let app = boot_test::<App>().await?;

    app.request.get("/").await.assert_status_ok();
    Ok(())
}
{%- endif %}
