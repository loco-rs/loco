// relations_test.rb:2150 `relation.to_a` then `relation.extending!(Module.new)` raises UnmodifiableRelation: a loaded
// relation cannot change (Loco has no `extending!`: an extension is a trait on the query, D217). Loading a `Query` (`all`) consumes it: the loaded relation is the
// `Vec` of rows, and the query it came from cannot be changed afterwards (it was moved).

use loco_orm::{Db, Model};
use loco_orm_conformance::models::Post;

async fn loaded(db: &Db) {
    let relation = Post::query();
    let _rows = relation.all().on(db).await;
    let _ = relation.order(Post::id);
}

fn main() {}
