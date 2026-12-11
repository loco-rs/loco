// inheritance_test.rb:191 `base_class_activerecord_error`: Rails raises ActiveRecordError, " doesn't belong in a
// hierarchy descending from ActiveRecord", when a class that is not a model includes the inheritance module. A model
// extends only another model.

use loco_orm::prelude::*;

#[model(table = "people", extends = String)]
pub struct NotAModel {
    pub id: Id<NotAModel>,
}

fn main() {}
