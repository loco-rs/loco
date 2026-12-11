// relations_test.rb:2323 `Comment.where(comments: 1).unscope(where: :unknown_column)` runs in Rails and removes nothing. A column is an
// associated item of the model, so a column the model does not have is not a name: `unscope(Comment::unknown_column)` does not compile.

use loco_orm::prelude::*;

#[model(table = "comments")]
pub struct Comment {
    pub id: Id<Comment>,
    pub comments: Option<i32>,
}

fn unscoped() -> Query<Comment> {
    Comment::filter(Comment::comments.eq(1)).unscope(Comment::unknown_column)
}

fn main() {}
