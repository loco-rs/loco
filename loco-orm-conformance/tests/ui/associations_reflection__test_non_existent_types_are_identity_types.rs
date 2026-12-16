// reflection_test.rb:118 `@first.type_for_attribute("attribute_that_doesnt_exist")` answers an identity type instead of a
// type. An attribute is a constant of the model is a column constant (`Topic::title`): one the table does not have is
// not a name.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn main() {
    let _ = Topic::attribute_that_doesnt_exist;
}
// probe-expects: E0599
