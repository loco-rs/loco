// to_sql_test.rb:286 `should escape LIMIT`: Arel quotes a string limit
// (`LIMIT 'omg'`). `limit` takes a `u64`, and no string converts into one.

use loco_orm::prelude::*;
use loco_orm_conformance::arel::User;

fn main() {
    let _ = User::query().limit("omg".into());
}
