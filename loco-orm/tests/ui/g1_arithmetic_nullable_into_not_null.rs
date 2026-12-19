include!("support/models.rs");
use loco_orm::sql::max;

// `MAX` is NULL over no rows, so the sum is nullable and does not fit `i32`.
#[allow(dead_code)]
async fn case(db: &Db) {
    let _: Result<Vec<i32>> = Post::query()
        .select(Post::votes + max(Post::votes))
        .all().on(db)
        .await;
}

fn main() {}
