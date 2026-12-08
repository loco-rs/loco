// migration/command_recorder_test.rb:641 `test_invert_drop_virtual_table_without_values`:
// Rails raises `IrreversibleMigration` for `drop_virtual_table :searchables, :fts5`, a
// module without its values, because the inverse needs both. loco-orm's
// `drop_virtual_table_with(name, module, values)` takes the whole definition, so the
// module-only call does not compile.

use loco_orm::migrate::Schema;

fn main() {
    let mut s = Schema::new();
    s.drop_virtual_table_with("searchables", "fts5");
}
