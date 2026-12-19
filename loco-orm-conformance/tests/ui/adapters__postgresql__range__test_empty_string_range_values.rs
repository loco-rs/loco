// postgresql/range_test.rb:640 `PostgresqlRange.create!(int4_range: "")` reads back nil: the empty
// string is cast to no range. A range column takes a `PgRange<i32>`; a string is not one.

use loco_orm::prelude::*;
use loco_orm::pg::PgRange;

#[model(table_name = "postgresql_ranges")]
pub struct PostgresqlRange {
    pub id: Id<PostgresqlRange>,
    pub int4_range: Option<PgRange<i32>>,
}

async fn make(db: &Db) -> Result<PostgresqlRange> {
    PostgresqlRange::new().set(PostgresqlRange::int4_range, "").create().on(db).await
}

fn main() {}
// probe-expects: E0277
