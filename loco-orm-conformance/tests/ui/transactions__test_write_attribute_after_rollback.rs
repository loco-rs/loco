// transactions_test.rb:1285 `topic.write_attribute(:id, nil)` on a persisted record. A persisted
// `Topic` holds `id: Id<Topic>`, not an `Option`, so there is no nil id to write.

use loco_orm_conformance::models::Topic;

fn clear(mut topic: Topic) {
    topic.id = None;
}

fn main() {}
