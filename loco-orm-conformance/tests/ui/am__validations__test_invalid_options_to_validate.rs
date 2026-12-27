// validations_test.rb:169 `Topic.validate :title, presence: true`: `presence` is not an option of `validate`.

use loco_orm::prelude::*;

#[model(primary_key = none, validate(with = title_rule, presence = true))]
struct Topic {
    title: Option<String>,
}

fn title_rule(_: &Validator<Topic>) {}

fn main() {}
