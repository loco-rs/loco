// model_test.rb:75 `SimpleModel.new(hello: "world")` raises `UnknownAttributeError`. An attribute is a
// constant of the model, so one the model does not have cannot be named.

use loco_orm::prelude::*;

#[model(primary_key = none)]
pub struct SimpleModel {
    pub attr: Option<String>,
}

fn build() {
    let _ = SimpleModel::new().set(SimpleModel::hello, "world");
}

fn main() {}
// probe-expects: E0599
