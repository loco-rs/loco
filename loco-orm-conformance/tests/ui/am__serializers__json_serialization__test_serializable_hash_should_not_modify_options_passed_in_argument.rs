// serializers/json_serialization_test.rb:124 `options = { except: :name }; @contact.serializable_hash(options)`: the caller's hash is left as it was.
// `serializable_hash` borrows the options, and an option cannot be added through a shared reference.

use loco_orm::prelude::*;
use loco_orm::Serializable;

#[derive(serde::Serialize)]
#[model(primary_key = none)]
pub struct Contact {
    pub name: Option<String>,
}

fn probe(options: &Serializable<'_, Contact, Contact>) {
    let _ = options.only(Contact::name).serializable_hash();
}

fn main() {}
// probe-expects: E0507
