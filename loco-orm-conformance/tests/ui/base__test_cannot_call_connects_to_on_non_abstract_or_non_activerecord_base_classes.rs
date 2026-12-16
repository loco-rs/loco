// base_test.rb:1948: `Bird.connects_to(database: { writing: :arunit })` on a concrete class raises NotImplementedError. `Registry::connect` takes a `Base`, an abstract class; a model is a different type, so it is not accepted.

use loco_orm::prelude::*;
use loco_orm::{Base, Registry, Scope, ShardKey};

#[model(table_name = "birds")]
pub struct Bird {
    pub id: Id<Bird>,
}

fn takes(bird: Bird) {
    let _ = Registry::new().connect(bird, ShardKey::DEFAULT, todo!());
}

fn main() {}
