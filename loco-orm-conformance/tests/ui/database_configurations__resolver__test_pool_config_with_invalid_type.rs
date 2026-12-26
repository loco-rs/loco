// database_configurations/resolver_test.rb:146 `establish_connection(Object.new)` raises `TypeError`.
// `Db::connect` takes a URL (`&str`); any other value is not one.

use loco_orm::prelude::*;

async fn connect() {
    let _ = Db::connect(42_u8).await;
}

fn main() {}
// probe-expects: E0308
