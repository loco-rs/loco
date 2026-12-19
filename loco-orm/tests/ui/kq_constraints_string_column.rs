use loco_orm::prelude::*;

// A column is named by its field, never by a string.
#[model(table_name = "ui_comments", query_constraints = ("blog_id", "id"))]
pub struct Comment {
    pub id: Id<Comment>,
    pub blog_id: Option<i32>,
}

fn main() {}
