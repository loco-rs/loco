use rest_api::app;

#[tokio::main]
async fn main() -> loco_rs::Result<()> {
    app::main().await
}
