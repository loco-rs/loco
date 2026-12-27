// primary_keys_test.rb:221 `k.primary_key = "foo"` after the class was used: `quoted_primary_key` follows. A model's key is a
// constant of its type, the field its struct names.
use loco_orm::model::Keyed;
use loco_orm_conformance::models::FunnyJoke;

fn main() {
    <FunnyJoke as Keyed>::KEY_COLUMN = "foo";
}
