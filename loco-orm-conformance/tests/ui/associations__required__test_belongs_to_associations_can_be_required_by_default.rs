// required_test.rb:56 `belongs_to :parent` with `belongs_to_required_by_default`: a child created without its parent is not valid ("Parent must exist"). The required parent is the field's type, `Id<Parent>` (not an
// `Option`): a child created without its `parent_id` does not compile.

use loco_orm::prelude::*;

#[model(table_name = "parents")]
pub struct Parent {
    pub id: Id<Parent>,
}

#[model(table_name = "children")]
#[belongs_to(parent: Parent)]
pub struct Child {
    pub id: Id<Child>,
    pub parent_id: Id<Parent>,
}

async fn create(db: &Db) -> Result<Child> {
    Child::create(NewChild {}).on(db).await
}

fn main() {}
