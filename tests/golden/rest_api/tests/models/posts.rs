use loco_rs::prelude::*;
use serial_test::serial;

use rest_api::models::posts::Post;

/// The `Post` model matches the table its migration created.
///
/// Counting rows runs a query over the table, which fails if the migration
/// never ran or the model and the schema disagree: a renamed column, a type
/// that does not round-trip. Extend it as the model grows.
#[tokio::test]
#[serial]
async fn can_query_posts() {
    let boot = crate::support::boot_test()
        .await
        .expect("Failed to boot test application");

    Post::count()
        .on(&boot.app_context.db)
        .await
        .expect("`posts` should be queryable: the model and its migration must agree");
}
