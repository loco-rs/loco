// to_sql_test.rb:596 `table[:name].overlaps(table[:name])` is `"users"."name" && "users"."name"`: the array operator between two text columns. `overlaps` is for array columns.

use loco_orm::prelude::*;
use loco_orm_conformance::arel::User;

fn main() {
    let _ = User::name.overlaps(User::name);
}
// probe-expects: E0599
