// callbacks_test.rb:485 `around_save(on: :create) { }` raises `ArgumentError` (unknown key
// `:on`). `Chain::around_save` takes the callback only; an `on` filter is an extra argument.

use loco_orm_conformance::models::Topic;
use loco_orm_conformance::prelude::*;

fn register(chain: &mut Chain<Topic>) {
    chain.around_save(&[Op::Create], |_| Ok(Box::new(|_| Ok(()))));
}

fn main() {}
