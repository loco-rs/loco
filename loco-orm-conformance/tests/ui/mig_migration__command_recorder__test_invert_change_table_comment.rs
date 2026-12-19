// migration/command_recorder_test.rb:270 `test_invert_change_table_comment`: Rails raises
// `IrreversibleMigration` for a comment change without `:from` and `:to`. loco-orm's
// `change_table_comment` takes `from` and `to`, so the one-value form does not compile.

use loco_orm::migrate::Schema;

fn main() {
    let mut s = Schema::new();
    s.change_table_comment("table", "comment");
}
