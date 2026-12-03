// postgres_test.rb:33 `should escape LIMIT`: the PostgreSQL visitor quotes a
// string limit (`LIMIT 'omg'`). `limit` takes a `u64`, and no string converts into
// one.

use loco_orm::prelude::*;
use loco_orm_conformance::arel::User;

fn main() {
    let _ = User::query().order_by(User::id.asc()).limit("omg".into());
}
