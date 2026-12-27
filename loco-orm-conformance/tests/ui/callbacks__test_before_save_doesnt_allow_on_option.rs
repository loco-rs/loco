// callbacks_test.rb:476 `before_save(on: :create) { }` raises `ArgumentError` ("Unknown key:
// :on. Valid keys are: :if, :unless, :prepend"). `Chain::before_save` takes the callback and
// nothing else, so an `on` filter is an extra argument.

use loco_orm_conformance::models::Topic;
use loco_orm_conformance::prelude::*;

fn register(chain: &mut Chain<Topic>) {
    chain.before_save(&[Op::Create], |_| Ok(()));
}

fn main() {}
