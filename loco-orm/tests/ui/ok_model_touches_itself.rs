//! `belongs_to :parent, class_name: "Node", touch: true`: a model may touch rows of its own table.
//! The future of a touch must not contain its own type, which the next Rust rejects.

use chrono::NaiveDateTime;
use loco_orm::prelude::*;

#[model(table_name = "nodes")]
#[belongs_to(parent: Node, foreign_key = parent_id, touch)]
pub struct Node {
    pub id: Id<Node>,
    pub parent_id: Option<Id<Node>>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
}

fn main() {}
