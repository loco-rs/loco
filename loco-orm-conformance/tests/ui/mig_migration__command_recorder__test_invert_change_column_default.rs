// migration/command_recorder_test.rb:237 `test_invert_change_column_default`:
// Rails raises `IrreversibleMigration` for `change_column_default :table, :column,
// "default_value"` (no `from:` / `to:`). loco-orm's `Schema::change_column_default(table, name,
// from, to)` takes both defaults, so the one-default call does not compile.

use loco_orm::migrate::Schema;

fn main() {
    let mut s = Schema::new();
    s.change_column_default("table", "column", "default_value");
}
