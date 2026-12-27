// attribute_assignment_test.rb:115 `Model.new(1)` raises ArgumentError: a hash must be passed.
// `assign` takes pairs of a name and a value.

use loco_orm::attributes::AttributeSet;

fn probe(model: &mut AttributeSet) {
    let _ = model.assign(1);
}

fn main() {}
// probe-expects: E0277
