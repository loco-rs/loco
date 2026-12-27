// migration/command_recorder_test.rb:254 `test_invert_change_column_comment`: Rails raises
// `IrreversibleMigration` ("change_column_comment is only reversible if given a :from and
// :to option") for `change_column_comment :table, :column, "comment"`. loco-orm's
// `change_column_comment` takes `from` and `to`, so the one-value form does not compile.

use loco_orm::migrate::Schema;

fn main() {
    let mut s = Schema::new();
    s.change_column_comment("table", "column", "comment");
}
