use loco_rs::cli;
use {{settings.module_name}}::app::App;

#[tokio::main]
async fn main() -> loco_rs::Result<()> {
    cli::main::<App>().await
}
