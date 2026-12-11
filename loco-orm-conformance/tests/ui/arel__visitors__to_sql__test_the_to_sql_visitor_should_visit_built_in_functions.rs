// to_sql_test.rb:148 `test_the to_sql visitor should visit built-in functions`: Arel builds `SUM(*)`, `MAX(*)`,
// `MIN(*)` and `AVG(*)` from `Arel.star`. An aggregate in loco-orm takes an expression of a type it can fold, and
// `*` is not one: only `count()` has the star form, so the other four do not compile (D66.4).

use loco_orm::expr::sum;
use loco_orm::prelude::*;
use loco_orm_conformance::arel::User;

fn main() {
    let _ = User::query().select(sum("*"));
}
