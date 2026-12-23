// validations/format_validation_test.rb:95 `validates_format_of :title`: neither `with` nor `without`.

use loco_orm::prelude::*;

#[model(primary_key = none)]
struct Topic {
    #[validate(format)]
    title: Option<String>,
}

fn main() {}
