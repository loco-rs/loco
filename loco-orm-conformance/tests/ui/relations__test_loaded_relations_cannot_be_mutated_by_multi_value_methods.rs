// relations_test.rb:2123 `relation.to_a` then `relation.where! "foo"` raises UnmodifiableRelation: a loaded
// relation cannot change. Loading a `Query` (`all`) consumes it: the loaded relation is the
// `Vec` of rows, and the query it came from cannot be changed afterwards (it was moved).

use loco_orm::prelude::*;
use loco_orm::{Db, Model};
use loco_orm_conformance::models::Post;

async fn loaded(db: &Db) {
    let relation = Post::query();
    let _rows = relation.all().on(db).await;
    let _ = relation.filter(Post::id.eq(Id::new(1)));
}

fn main() {}
