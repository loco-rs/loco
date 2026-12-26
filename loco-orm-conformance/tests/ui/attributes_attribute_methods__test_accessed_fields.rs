// attribute_methods_test.rb:1368 `model.title; model.accessed_fields`: a record remembers which attributes were read.
// A record is a plain struct; reading a field has no hook, so a record cannot report which fields were read.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe(topic: Topic) {
    let _ = &topic;
    let _ = topic.accessed_fields();
}

fn main() {}
// probe-expects: E0599
