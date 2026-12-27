use saas::app;

#[tokio::main]
async fn main() -> loco_rs::Result<()> {
    app::main().await
}
