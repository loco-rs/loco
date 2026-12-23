// attribute_assignment_test.rb:79 `model.assign_attributes(hz: 1)` raises UnknownAttributeError.
// An attribute is assigned through its column constant; there is none for `hz`.

use loco_orm::prelude::*;

#[model(primary_key = none)]
pub struct Model {
    pub name: Option<String>,
    pub description: Option<String>,
}

fn probe() {
    let _ = Model::new().set(Model::hz, 1);
}

fn main() {}
// probe-expects: E0599
