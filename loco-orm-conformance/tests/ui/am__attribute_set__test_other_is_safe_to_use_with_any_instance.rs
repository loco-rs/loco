// attribute_set_test.rb `attribute_set == Object.new` is false and does not raise.
// A set is compared with a set only.

use loco_orm::attributes::AttributeSet;

fn probe(set: &AttributeSet) -> bool {
    *set == "another object"
}

fn main() {}
// probe-expects: E0308
