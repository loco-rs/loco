// to_sql_test.rb:299 `table.where(table[:name].eq(0)).take(1)` compiles `"users"."name" = 0 LIMIT 1`: an integer compared with a string column. A condition takes a value of the column's own type, so `0` against `name` does not compile.

use loco_orm::prelude::*;
use loco_orm_conformance::arel::User;

fn main() {
    let _ = User::filter(User::name.eq(0)).limit(1);
}
