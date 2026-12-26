// connection_handlers_sharding_db_test.rb:274 `ActiveRecord::Base.connected_to { }` raises ArgumentError
// ("must provide a `shard` and/or `role`."). A `Scope` swap names its role and shard as arguments
// (`connected_to(role, shard)`, `role(..)`, `shard(..)`), so a swap with neither does not compile.

use loco_orm::{Base, Scope};

fn main() {
    let base = Base("ActiveRecord::Base");
    let _scope = Scope::new().on(&[base]).connected_to();
}
// probe-expects: E0061
