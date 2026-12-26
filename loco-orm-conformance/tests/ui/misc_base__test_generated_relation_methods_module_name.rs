// base_test.rb:114 `Post.send(:generated_relation_methods).inspect` is `Post::GeneratedRelationMethods`.
// Scope methods are not in a generated module; there is no module to inspect.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe() {
    Topic::generated_relation_methods();
}

fn main() {}
// probe-expects: E0599
