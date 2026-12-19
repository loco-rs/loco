// validations/uniqueness_validation_test.rb:563 `key2.key_number = 10` on a record whose custom
// primary key is validated for uniqueness. The key has no typed setter and `set_some` refuses
// it, so a record's key cannot be changed to another record's.

use loco_orm::prelude::*;

#[model(table_name = "keyboards")]
pub struct Keyboard {
    #[primary_key]
    pub key_number: i64,
    pub name: Option<String>,
}

fn main() {
    let _ = |key2: Keyboard| key2.change().set_some(Keyboard::key_number, Some(10));
}
