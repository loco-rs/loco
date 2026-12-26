// attribute_assignment_test.rb:89 `attribute_writer_missing(name, value)` takes the assignments no writer takes.
// An assignment names a column constant, so none is left without a writer.

use loco_orm::prelude::*;

#[model(primary_key = none)]
pub struct Model {
    pub name: Option<String>,
    pub description: Option<String>,
}

fn probe() {
    let _ = Model::new().set(Model::unknown, "attribute");
}

fn main() {}
// probe-expects: E0599
