use blog::app::App;
use loco_rs::cli;

#[allow(clippy::result_large_err)]
#[tokio::main]
async fn main() -> loco_rs::Result<()> {
    cli::main::<App>().await
}
