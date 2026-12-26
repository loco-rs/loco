// migration/command_recorder_test.rb:613 `test_invert_rename_enum_value_without_from`:
// Rails raises `IrreversibleMigration` for `rename_enum_value :dog_breed, to: :retriever`,
// because the inverse needs the old value. loco-orm's `rename_enum_value(name, from, to)`
// takes both values, so a call without `from` does not compile.

use loco_orm::migrate::Schema;

fn main() {
    let mut s = Schema::new();
    s.rename_enum_value("dog_breed", "retriever");
}
