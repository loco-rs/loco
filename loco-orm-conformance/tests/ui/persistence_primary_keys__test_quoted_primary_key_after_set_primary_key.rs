// primary_keys_test.rb:221 `k.primary_key = "foo"` on a model class: the key is reassigned at
// runtime and `quoted_primary_key` follows. A model's key is the field its struct names, fixed when
// it compiles: there is no runtime key setter.

use loco_orm::prelude::*;

#[model(table_name = "bar")]
pub struct Bar {
    pub id: Id<Bar>,
}

fn main() {
    Bar::set_primary_key("foo");
}
// probe-expects: E0599
