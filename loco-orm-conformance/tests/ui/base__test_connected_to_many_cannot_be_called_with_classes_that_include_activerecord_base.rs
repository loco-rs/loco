// base_test.rb:2010: `connected_to_many([ActiveRecord::Base])` raises NotImplementedError. A scope's classes are `Base`s, never the model class of the base itself.

use loco_orm::prelude::*;
use loco_orm::{Base, Registry, Scope, ShardKey};

#[model(table_name = "birds")]
pub struct Bird {
    pub id: Id<Bird>,
}

fn takes(bird: Bird) {
    let _ = Scope::new().on(&[bird]).role(loco_orm::Role::Writing);
}

fn main() {}
