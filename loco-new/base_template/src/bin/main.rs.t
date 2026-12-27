use {{settings.module_name}}::app;

#[tokio::main]
async fn main() -> loco_rs::Result<()> {
    app::main().await
}
