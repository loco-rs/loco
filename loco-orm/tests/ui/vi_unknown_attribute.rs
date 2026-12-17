// `UnoverloadedType.new(non_existent_decimal: 1)` raises `UnknownAttributeError`: a model that does not
// declare the attribute has no setter for it.
use loco_orm::prelude::*;

#[model(table_name = "overloaded_types")]
pub struct Unoverloaded {
    pub id: Id<Unoverloaded>,
    pub string_with_default: Option<String>,
}

fn main() {
    let _ = Unoverloaded::new().set(Unoverloaded::non_existent_decimal, 1);
}
// probe-expects: E0599
