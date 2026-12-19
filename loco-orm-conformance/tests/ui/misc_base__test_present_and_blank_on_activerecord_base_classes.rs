// base_test.rb:1933 `Topic.present?` and `Topic.blank?` on the class.
// A model type is not a collection: emptiness is asked of a query (`Topic::query().exists(..)`).

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe() {
    Topic::is_present_class();
}

fn main() {}
// probe-expects: E0599
