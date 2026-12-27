use loco_orm::prelude::*;

#[model(table_name = "ui_comments", query_constraints = (blog_id, nope))]
pub struct Comment {
    pub id: Id<Comment>,
    pub blog_id: Option<i32>,
}

fn main() {}
