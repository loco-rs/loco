//! Rails `range_test` `test_empty_string_range_values`: `"".."z"` where a `tstzrange` is
//! expected. A `tstzrange` holds `PgRange<Timestamp>`, so a string bound cannot be assigned.
use loco_orm::pg::PgRange;
use loco_orm::prelude::*;

#[model(table_name = "ranges")]
pub struct Row {
    pub id: Id<Row>,
    pub tz_range: Option<PgRange<Timestamp>>,
}

fn main() {
    let _ = Row::new().set(Row::tz_range, PgRange::from(String::new()..String::from("z")));
}
