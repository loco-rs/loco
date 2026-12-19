// has_one_associations_test.rb:778 `has_one :thing, counter_cache: true` raises `ArgumentError`. A `has_one` has no `counter_cache` option; the macro rejects it.

use loco_orm::prelude::*;

#[model(table_name = "owners")]
#[has_one(thing: Thing, counter_cache = things_count)]
pub struct Owner {
    pub id: Id<Owner>,
}

#[model(table_name = "things")]
pub struct Thing {
    pub id: Id<Thing>,
    pub owner_id: Option<Id<Owner>>,
}

fn main() {}
