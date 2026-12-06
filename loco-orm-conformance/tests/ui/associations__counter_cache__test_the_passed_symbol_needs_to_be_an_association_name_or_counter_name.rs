// counter_cache_test.rb:278 `the_passed_symbol_needs_to_be_an_association_name_or_counter_name`: Rails raises
// `ArgumentError: 'Topic' has no association called 'undefined_count'`. `reset` takes a relation
// of the model, so a name that is not one is an unresolved item.

use loco_orm::prelude::*;

#[model(table = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub replies_count: Option<i32>,
}

async fn run(db: &Db) -> Result<u64> {
    Topic::counters([Id::<Topic>::new(1)]).reset(Topic::undefined_count).update(db).await
}

fn main() {}
