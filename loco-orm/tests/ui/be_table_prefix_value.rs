use loco_orm::prelude::*;

// `table_prefix` takes a string literal.
#[model(table_prefix = 3)]
pub struct Widget {
    pub id: Id<Widget>,
}

fn main() {}
