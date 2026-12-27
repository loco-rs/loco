// base_test.rb:1933 `Topic.present?` and `Topic.blank?` on the class run no query and are always true and false.
// A model type is not a value, so it is never blank and there is nothing to ask; rows are asked for with `exists()`.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe() {
    Topic::is_present();
}

fn main() {}
// probe-expects: E0599
