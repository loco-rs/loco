// to_sql_test.rb:590 `table[:name].contains(table[:name])` is `"users"."name" @> "users"."name"`: the array operator between two text columns. `contains` on text takes a literal, not a column.

use loco_orm::prelude::*;
use loco_orm_conformance::arel::User;

fn main() {
    let _ = User::name.contains(User::name);
}
