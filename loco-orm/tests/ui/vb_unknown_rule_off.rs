// `= false` turns a rule off, but the rule must exist.
use loco_orm::prelude::*;

#[model]
struct Topic {
    id: i64,
    #[validate(presence = false, presense = false)]
    title: String,
}

fn main() {}
