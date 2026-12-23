// validations/format_validation_test.rb:72 `validates_format_of :title, with: /^Valid Title$/`: `^` and `$`
// match at each line, which Rails refuses without `multiline: true`.

use loco_orm::prelude::*;

#[model(primary_key = none)]
struct Topic {
    #[validate(format(with = "^Valid Title$"))]
    title: Option<String>,
}

fn main() {}
