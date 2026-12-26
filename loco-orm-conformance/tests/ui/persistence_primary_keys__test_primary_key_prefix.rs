// primary_keys_test.rb:164 `ActiveRecord::Base.primary_key_prefix_type = :table_name` then
// `Topic.reset_primary_key` gives `topicid`: the key's name is derived at run time. A model's key is
// the field its struct names, fixed when it compiles: there is no prefix setting.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
}

fn main() {
    Topic::reset_primary_key();
}
// probe-expects: E0599
