//! A string range has no built-in range type: `PgRange<String>` is not a column type. A
//! user-defined range type is declared with `CustomRangeType` and used as `PgRange<CustomRange<R>>`.
use loco_orm::pg::PgRange;
use loco_orm::prelude::*;

#[model(table_name = "ranges")]
pub struct Row {
    pub id: Id<Row>,
    pub string_range: Option<PgRange<String>>,
}

fn main() {}
