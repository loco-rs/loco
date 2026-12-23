// `inclusion` and `exclusion` take a list, a range or a text, never one number or nothing.
use loco_orm::prelude::*;

#[model]
struct Topic {
    id: i64,
    #[validate(inclusion = 0)]
    title: Option<String>,
    #[validate(inclusion = None)]
    state: Option<String>,
}

fn main() {}
