// reflection_test.rb:145 `Reflection.create(:has_many, "plurales_irregulares", ..).class_name` is "PluralIrregular" once
// the inflector knows the word: Rails derives the class from the association's name. A relation always names its
// target type (`#[has_many(name: Target)]`), so no inflection is asked for one: a name alone does not compile.

use loco_orm::prelude::*;

#[model(table_name = "firms")]
#[has_many(plurales_irregulares)]
pub struct Firm {
    pub id: Id<Firm>,
}

fn main() {}
