//! Rails `range_test` `test_ranges_correctly_escape_input`: a string pair is assigned to an
//! `int8range` and the server must treat it as data. Here an `int8range` holds `PgRange<i64>`,
//! so a string bound cannot be assigned at all.
use loco_orm::pg::PgRange;
use loco_orm::prelude::*;

#[model(table_name = "ranges")]
pub struct Row {
    pub id: Id<Row>,
    pub int8_range: Option<PgRange<i64>>,
}

fn main() {
    let _ = Row::new().set(Row::int8_range, PgRange::from("-1,2]'; DROP TABLE ranges; --".."a"));
}
