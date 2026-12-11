// base_test.rb:2004: `SecondAbstractClass.connected_to_many([..])` raises NotImplementedError: the swap of several classes belongs to `ActiveRecord::Base`. `Scope::on(&[..])` is the one entry; it takes `Base`s only, and a model class is not one.

use loco_orm::prelude::*;
use loco_orm::{Base, Registry, Scope, ShardKey};

#[model(table = "birds")]
pub struct Bird {
    pub id: Id<Bird>,
}

fn main() {
    let _ = Scope::new().on(&[Bird, Bird]).role(loco_orm::Role::Writing);
}
