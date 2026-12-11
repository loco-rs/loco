// to_sql_test.rb:165 `test_the to_sql visitor should visit built-in functions operating on distinct values`: Arel
// builds `SUM(DISTINCT *)`, `MAX(DISTINCT *)` and the rest over `Arel.star`. `*` is not an expression an aggregate
// takes, so only `count_distinct` over a column exists and the star forms do not compile (D66.4).

use loco_orm::expr::sum_distinct;
use loco_orm::prelude::*;
use loco_orm_conformance::arel::User;

fn main() {
    let _ = User::query().select(sum_distinct("*"));
}
