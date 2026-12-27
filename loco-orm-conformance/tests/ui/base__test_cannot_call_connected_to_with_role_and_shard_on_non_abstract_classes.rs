// base_test.rb:1956: `Bird.connected_to(role:, shard:)` on a concrete class raises NotImplementedError. A scope swaps `Base`s (`Scope::on(&[Base])`); a model is not one.

use loco_orm::prelude::*;
use loco_orm::{Base, Registry, Scope, ShardKey};

#[model(table_name = "birds")]
pub struct Bird {
    pub id: Id<Bird>,
}

fn takes(bird: Bird) {
    let _ = Scope::new().on(&[bird]).connected_to(loco_orm::Role::Reading, ShardKey::DEFAULT);
}

fn main() {}
