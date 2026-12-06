// transaction_callbacks_test.rb:457: `Topic.after_rollback(on: :save)` and
// `on: "create"` raise `ArgumentError` (":on conditions ... have to be one of [:create, :destroy,
// :update]"). The `on` filter is a slice of `Op` (`Create`, `Update`, `Delete`), so neither a
// `save` marker nor a string compiles.

use loco_orm_conformance::ar::assoc::d2::D2Topic;
use loco_orm_conformance::prelude::*;

fn register(chain: &mut Chain<D2Topic>) {
    chain.after_rollback_on(&[Op::Save], |_, _| ());
    chain.after_rollback_on(&["create"], |_, _| ());
}

fn main() {}
