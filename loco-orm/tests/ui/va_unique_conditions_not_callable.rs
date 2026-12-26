// `unique(conditions = ..)` takes a function (Rails: a non-callable `conditions:` is an ArgumentError).
use loco_orm::prelude::*;

const ONLY: i32 = 1;

#[model(table_name = "va_topics")]
pub struct Topic {
    pub id: Id<Topic>,
    #[validate(uniqueness(conditions = ONLY))]
    pub title: String,
}

fn main() {}
