//! Rails `range_test` `test_infinity_values`: `-Float::INFINITY..Float::INFINITY` is assigned to
//! an `int4range`. An `int4range` holds `PgRange<i32>`, so a float bound cannot be assigned.
use loco_orm::pg::PgRange;
use loco_orm::prelude::*;

#[model(table_name = "ranges")]
pub struct Row {
    pub id: Id<Row>,
    pub int4_range: Option<PgRange<i32>>,
}

fn main() {
    let _ = Row::new().set(Row::int4_range, PgRange::from(f64::NEG_INFINITY..f64::INFINITY));
}
