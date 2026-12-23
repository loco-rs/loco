// validations/format_validation_test.rb:103 `validates_format_of :title, with: "clearly not a regexp"`. A text
// is how loco-orm writes a regexp, so the value that is none is a number.

use loco_orm::prelude::*;

#[model(primary_key = none)]
struct Topic {
    #[validate(format(with = 5))]
    title: Option<String>,
}

fn main() {}
