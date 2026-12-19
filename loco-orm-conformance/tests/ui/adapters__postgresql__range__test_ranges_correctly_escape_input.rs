// postgresql/range_test.rb:525 `update_all(int8_range: "-1,2]'; DROP TABLE ..; --".."a")`: a range of
// strings assigned to an integer range column is escaped, not executed. A range column takes a
// `PgRange<i64>`: a range of strings is not one, so the injected text cannot reach the column.

use loco_orm::prelude::*;
use loco_orm::pg::PgRange;

#[model(table_name = "postgresql_ranges")]
pub struct PostgresqlRange {
    pub id: Id<PostgresqlRange>,
    pub int8_range: Option<PgRange<i64>>,
}

async fn bad(db: &Db) -> Result<u64> {
    PostgresqlRange::query()
        .change()
        .set(PostgresqlRange::int8_range, "-1,2]'; DROP TABLE postgresql_ranges; --".."a")
        .update_all().on(db)
        .await
}

fn main() {}
// probe-expects: E0277
