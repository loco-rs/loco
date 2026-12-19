// counter_cache_test.rb:278 `the_passed_symbol_needs_to_be_an_association_name_or_counter_name`: Rails raises
// `ArgumentError: 'Topic' has no association called 'undefined_count'`. `reset` takes a relation
// of the model, so a column (or any name that is not a counted relation) does not satisfy the bound.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
#[has_many(replies: Reply, foreign_key = parent_id, counter_cache = replies_count)]
pub struct Topic {
    pub id: Id<Topic>,
    pub replies_count: Option<i32>,
}

async fn run(db: &Db) -> Result<u64> {
    Topic::counters([Id::<Topic>::new(1)]).reset(Topic::replies_count).update(db).await
}

fn main() {}

#[model(table_name = "topics")]
pub struct Reply {
    pub id: Id<Reply>,
    pub parent_id: Option<Id<Topic>>,
}
