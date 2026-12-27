// validations/format_validation_test.rb:107 `validates_format_of :title, without: "clearly not a regexp"`. A
// text is how loco-orm writes a regexp, so the value that is none is a number.

use loco_orm::prelude::*;

#[model(primary_key = none)]
struct Topic {
    #[validate(format(without = 5))]
    title: Option<String>,
}

fn main() {}
