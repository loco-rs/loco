// connection_handlers_sharding_db_test.rb:281 `connects_to(database: .., shards: ..)` raises ArgumentError
// ("`connects_to` can only accept a `database` or `shards` argument, but not both arguments."). A
// `Registry::connect` registers one `Db` for one base and one shard, so giving it a second database
// for the same call does not compile.

use loco_orm::{Base, Db, Registry, ShardKey};

async fn registry(writing: Db, shard_one: Db) -> Registry {
    let base = Base("ActiveRecord::Base");
    Registry::new().connect(base, ShardKey::DEFAULT, writing, ShardKey("shard_one"), shard_one)
}

fn main() {}
// probe-expects: E0061
