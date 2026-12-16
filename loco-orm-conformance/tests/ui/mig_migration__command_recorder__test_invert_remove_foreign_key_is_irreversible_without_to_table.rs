// command_recorder_test.rb:500: `remove_foreign_key :dogs, column: :person_id` has no
// `to_table` and is irreversible in Rails. `Schema::remove_foreign_key` requires the
// referenced table.

use loco_orm::migrate::Schema;

fn main() {
    let mut s = Schema::new();
    s.remove_foreign_key("dogs").column("person_id");
}
