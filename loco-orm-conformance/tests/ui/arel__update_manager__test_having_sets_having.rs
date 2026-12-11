// update_manager_test.rb:26 `update_manager.having("count(posts.id) >= 2")`: Arel takes a HAVING clause as text. A HAVING
// condition is a typed condition; text is not one.

use loco_orm::prelude::*;
use loco_orm_conformance::arel::User;

fn main() {
    let _ = User::query().having("count(posts.id) >= 2");
}
