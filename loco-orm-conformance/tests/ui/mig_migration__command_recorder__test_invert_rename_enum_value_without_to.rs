// migration/command_recorder_test.rb:619 `test_invert_rename_enum_value_without_to`:
// Rails raises `IrreversibleMigration` for `rename_enum_value :dog_breed, from: :beagle`,
// because the inverse needs the new value. loco-orm's `rename_enum_value(name, from, to)`
// takes both values, so a call without `to` does not compile.

use loco_orm::migrate::Schema;

fn main() {
    let mut s = Schema::new();
    s.rename_enum_value("dog_breed");
}
