// validations/format_validation_test.rb:72 `validates_format_of :title, with: /^Valid Title$/`: `^` and `$`
// match at each line in Ruby, `(?m)` in Rust's syntax, which is refused without `multiline`.

use loco_orm::prelude::*;

#[model(primary_key = none)]
struct Topic {
    #[validate(format(with = "(?m)^Valid Title$"))]
    title: Option<String>,
}

fn main() {}
