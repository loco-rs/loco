// attributes_test.rb:142 `UnoverloadedType.new(non_existent_decimal: 1)` raises
// `UnknownAttributeError`. A row is built with one typed setter per column, so an attribute the
// model does not have is not a method.

use loco_orm::prelude::*;

#[model(table = "overloaded_types")]
pub struct UnoverloadedType {
    pub id: Id<UnoverloadedType>,
    pub unoverloaded_float: Option<f64>,
}

fn build() {
    let _ = UnoverloadedType::new().non_existent_decimal(1);
}

fn main() {}
