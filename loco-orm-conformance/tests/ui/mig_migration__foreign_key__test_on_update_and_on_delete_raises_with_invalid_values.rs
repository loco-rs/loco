// migration/foreign_key_test.rb:334 `add_foreign_key ..., on_delete: :invalid` and `on_update:
// :invalid` raise `ArgumentError`. `on_delete` and `on_update` take an `OnDelete` variant, so an
// action named by a string does not compile.

use loco_orm::migrate::Schema;

fn main() {
    let mut s = Schema::new();
    s.add_foreign_key("astronauts", "rockets").column("rocket_id")
        .on_delete("invalid")
        .on_update("invalid");
}
