// to_sql_test.rb:858 `Table.new(:users).alias("zomgusers")[:id].eq "3"` compares an integer key with the text `3`. A key is an `Id<User>`: a string does not type-check.

use loco_orm::prelude::*;
use loco_orm_conformance::arel::User;

fn main() {
    let _ = User::id.eq("3");
}
