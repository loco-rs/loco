//! Unit Q5 (D172): models of the finder / calculations remainder.
#![allow(missing_docs)]

use super::t3::{as_class, topic_row, yaml_scalar, Topic};
use crate::ser::Ser;
use loco_orm::prelude::*;
use loco_orm::Model;
use serde_json::Value;

topic_row! {
    /// `Topic.implicit_order_column = "title"`, as a whole record (`serialize :content` read as text).
    #[model(table = "topics", implicit_order = [title])]
    TopicByTitle, Option<String>
}
