// validations/format_validation_test.rb:99 `validates_format_of :title, with: /this/, without: /that/`.

use loco_orm::prelude::*;

#[model(primary_key = none)]
struct Topic {
    #[validate(format(with = "this", without = "that"))]
    title: Option<String>,
}

fn main() {}
