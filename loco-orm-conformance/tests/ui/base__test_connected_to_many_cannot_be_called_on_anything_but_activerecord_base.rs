// base_test.rb:2004: `SecondAbstractClass.connected_to_many([..])` raises NotImplementedError: the swap of several classes belongs to `ActiveRecord::Base`. `Scope::on(&[..])` is the one entry; it takes `Base`s only, and a model class is not one.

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
