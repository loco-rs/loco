// base_test.rb:1646 `AbstractCompany.attribute_names` is empty.
// A model is a struct with its columns: there are no abstract classes.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe() {
    Topic::attribute_names_of_abstract();
}

fn main() {}
// probe-expects: E0599
