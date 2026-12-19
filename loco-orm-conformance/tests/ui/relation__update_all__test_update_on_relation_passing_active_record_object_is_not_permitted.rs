// update_all_test.rb:356 `test_update_on_relation_passing_active_record_object_is_not_permitted`:
// `Topic.where(id: topic.id).update(topic, title: "Bar")` raises `ArgumentError`. A changeset
// setter takes a value of the column's type, not a record, so it does not compile.

use loco_orm_conformance::ar::assoc::r4::R4Post;
use loco_orm_conformance::prelude::*;

async fn run(db: &Db, post: R4Post) {
    let _ = R4Post::filter(R4Post::id.eq(post.id)).change().set(R4Post::title, post).update_all().on(db).await;
}

fn main() {}
