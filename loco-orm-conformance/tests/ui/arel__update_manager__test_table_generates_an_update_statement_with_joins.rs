// update_manager_test.rb:122 a join source without a condition is written `INNER JOIN "posts"`, with no `ON`. A typed join takes
// the condition as its argument, so one without it does not compile.
use loco_orm::prelude::*;
use loco_orm_conformance::arel::{User, Users2};

fn main() {
    let _ = User::query().join_as::<Users2, _, _>();
}
