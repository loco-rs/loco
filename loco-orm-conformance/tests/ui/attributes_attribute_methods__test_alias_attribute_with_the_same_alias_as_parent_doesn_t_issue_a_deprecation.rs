// attribute_methods_test.rb:1503 `assert_not_deprecated { ChildWithAnAliasFromAbstractClass.new }`: a duplicated alias is deprecated and warns.
// There is no abstract parent and no deprecation machinery for an alias: it is a compiled constant.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe() {
    let _ = Topic::deprecator();
}

fn main() {}
// probe-expects: E0599
