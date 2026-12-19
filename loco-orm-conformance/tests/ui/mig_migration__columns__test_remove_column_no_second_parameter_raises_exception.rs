// migration/columns_test.rb:363 `test_remove_column_no_second_parameter_raises_exception`:
// Rails raises `ArgumentError` for `remove_column("funny")`. loco-orm's
// `Schema::remove_column(table, name)` takes both, so the call does not compile.

use loco_orm::migrate::Schema;

fn main() {
    let mut s = Schema::new();
    s.remove_column("funny");
}
