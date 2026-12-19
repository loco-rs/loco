// command_recorder_test.rb:376: `remove_index :table` (no column) is irreversible in Rails.
// `Schema::remove_index(table, columns)` requires the columns.

use loco_orm::migrate::Schema;

fn main() {
    let mut s = Schema::new();
    s.remove_index("table");
}
