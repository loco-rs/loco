// relation/mutation_test.rb:9: `#{method}!` (annotate!, eager_load!, group!, includes!, joins!, preload!, references!, ..): `relation.annotate!(:foo)` changes `relation` itself and the test reads `relation.annotate_values` afterwards. A query is a value and each builder takes it by value, so the bang form (one shared relation changed in place) does not exist: the query used after `limit` was moved into it does not compile.

use loco_orm_conformance::models::Post;
use loco_orm_conformance::prelude::*;

fn main() {
    let relation = Post::query();
    let _changed = relation.limit(5);
    let _read_back = relation.skips_query_cache();
}
