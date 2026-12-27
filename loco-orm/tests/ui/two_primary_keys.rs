//! `#[primary_key]` on each column of a join table: the message has the form that works.
use loco_orm::prelude::*;

#[model(table_name = "posts_tags")]
pub struct Tagging {
    #[primary_key]
    pub tag_id: i64,
    #[primary_key]
    pub post_id: i64,
}

fn main() {}
