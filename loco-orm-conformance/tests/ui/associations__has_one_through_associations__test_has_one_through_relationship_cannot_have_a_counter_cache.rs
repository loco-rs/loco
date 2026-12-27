// has_one_through_associations_test.rb:424 `has_one :thing, through: :other_thing, counter_cache: true` raises `ArgumentError`. A `has_one` has no `counter_cache` option; the macro rejects it.

use loco_orm::prelude::*;

#[model(table_name = "owners")]
#[has_one(other_thing: OtherThing)]
#[has_one(thing: Thing, through = other_thing, counter_cache = things_count)]
pub struct Owner {
    pub id: Id<Owner>,
}

#[model(table_name = "other_things")]
#[belongs_to(owner: Owner)]
pub struct OtherThing {
    pub id: Id<OtherThing>,
    pub owner_id: Id<Owner>,
}

#[model(table_name = "things")]
pub struct Thing {
    pub id: Id<Thing>,
}

fn main() {}
