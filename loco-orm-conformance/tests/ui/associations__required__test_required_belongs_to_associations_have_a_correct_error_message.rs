// required_test.rb:109 `belongs_to :parent, required: true`: a child created without its parent is not valid ("Parent must exist"). The required parent is the field's type, `Id<Parent>` (not an
// `Option`): a child created without its `parent_id` does not compile.

use loco_orm::prelude::*;

#[model(table = "parents")]
pub struct Parent {
    pub id: Id<Parent>,
}

#[model(table = "children")]
#[belongs_to(parent: Parent)]
pub struct Child {
    pub id: Id<Child>,
    pub parent_id: Id<Parent>,
}

async fn create(db: &Db) -> Result<Child> {
    Child::new().create(db).await
}

fn main() {}
