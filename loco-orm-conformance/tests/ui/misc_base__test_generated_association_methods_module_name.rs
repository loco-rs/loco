// base_test.rb:109 `Post.send(:generated_association_methods).inspect` is `Post::GeneratedAssociationMethods`.
// Association readers are not in a generated module; there is no module to inspect.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe() {
    Topic::generated_association_methods();
}

fn main() {}
// probe-expects: E0599
