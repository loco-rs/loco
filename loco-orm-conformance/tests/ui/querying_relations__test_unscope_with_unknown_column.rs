// relations_test.rb:2327 `Comment.where(comments: 1).unscope(where: :unknown_column)`: Rails
// ignores a column the table does not have. `unscope` takes a column constant, and
// `Comment::unknown_column` does not exist: a name that cannot be unscoped cannot be written
// (the D3506 non-field rule).

use loco_orm::prelude::*;

#[model(table_name = "comments")]
pub struct Comment {
    pub id: Id<Comment>,
    pub comments: Option<i32>,
}

async fn bad(db: &Db) -> Result<Vec<Comment>> {
    Comment::filter(Comment::comments.eq(1))
        .unscope(Comment::unknown_column)
        .all().on(db)
        .await
}

fn main() {}
// probe-expects: E0599
