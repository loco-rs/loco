use rest_api::app::App;
use rest_api::models::post::Post;

use loco_rs::testing::prelude::*;

/// The `Post` model matches the table its migration created.
///
/// Counting rows runs a query over the table, which fails if the migration
/// never ran or the model and the schema disagree: a renamed column, a type
/// that does not round-trip. Extend it as the model grows.
#[tokio::test]
async fn can_query_posts() -> Result<()> {
    let app = boot_test::<App>().await?;

    app.scope(async { Post::count().await }).await?;
    Ok(())
}
