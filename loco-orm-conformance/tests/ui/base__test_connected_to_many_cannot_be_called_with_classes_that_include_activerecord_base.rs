// base_test.rb:2010: `connected_to_many([ActiveRecord::Base])` raises NotImplementedError. A scope's classes are `Base`s, never the model class of the base itself.

use loco_orm::prelude::*;
use loco_orm::{Base, Registry, Scope, ShardKey};

#[model(table = "birds")]
pub struct Bird {
    pub id: Id<Bird>,
}

fn main() {
    let _ = Scope::new().on(&[Bird]).role(loco_orm::Role::Writing);
}
