// callbacks_test.rb:494 `after_save(on: :create) { }` raises `ArgumentError` (unknown key
// `:on`). `Chain::after_save` takes the callback only; an `on` filter is an extra argument.

use loco_orm_conformance::models::Topic;
use loco_orm_conformance::prelude::*;

fn register(chain: &mut Chain<Topic>) {
    chain.after_save(&[Op::Create], |_| Ok(()));
}

fn main() {}
