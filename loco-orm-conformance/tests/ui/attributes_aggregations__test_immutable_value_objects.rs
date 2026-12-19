// aggregations_test.rb:28 `customers(:david).balance.instance_eval { @amount = 20 }` raises
// FrozenError: a composed value object is frozen. A `Composed` value is a Rust value; writing
// one of its fields through a binding that is not `mut` does not compile.

use loco_orm_conformance::ar::assoc::q3::Money;

fn main() {}

fn change(balance: Money) {
    balance.amount = 20;
}
