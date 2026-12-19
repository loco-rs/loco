// insert_manager_test.rb:89 `test_insert inserts null`: Arel writes
// `INSERT INTO "users" ("id") VALUES (NULL)`. `users.id` is the primary key, a NOT NULL
// column, and NULL cannot be given to one (D66.4, SPEC §6.2), so the row does not compile.

use loco_orm::prelude::*;
use loco_orm_conformance::arel::User;

fn main() {
    let _ = User::new().set(User::id, None::<Id<User>>);
}
