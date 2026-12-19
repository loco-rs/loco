// primary_keys_test.rb:111 `Keyboard.new.id` and `.key_number` are nil before saving. A record not
// yet created is a `NewKeyboard` builder: its key column is the database's to assign, so the
// builder has no `key_number` to read.

use loco_orm::prelude::*;

#[model(table_name = "keyboards")]
pub struct Keyboard {
    #[primary_key]
    pub key_number: i64,
    pub name: Option<String>,
}

fn main() {
    let keyboard = Keyboard::new();
    let _ = keyboard.key_number;
}
