// reflection_test.rb:145 `ActiveSupport::Inflector.inflections { |inflect| inflect.irregular "plural_irregular", "plurales_irregulares" }` registers an irregular inflection at run time, and `Reflection.create(:has_many, "plurales_irregulares", ..).class_name` is then "PluralIrregular". A relation names its target type (`#[has_many(name: Target)]`) instead of deriving a class from the association's name, and the table-name inflections are fixed at compile time: there is no run-time inflection registry to add an irregular word to.

use loco_orm_conformance::prelude::*;

fn main() {
    loco_orm::inflections::irregular("plural_irregular", "plurales_irregulares");
}

// probe-expects: E0433
