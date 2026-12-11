// relation/mutation_test.rb:61: `#{method}!` (distinct!, offset!, readonly!, ..): `relation.offset!(:foo)` changes `relation` itself, read back as `relation.offset_value`. A query is a value and each builder takes it by value, so the bang form (one shared relation changed in place) does not exist: the query used after `limit` was moved into it does not compile.

use loco_orm_conformance::models::Post;
use loco_orm_conformance::prelude::*;

fn main() {
    let relation = Post::query();
    let _changed = relation.limit(5);
    let _read_back = relation.skips_query_cache();
}
