// migration/unique_constraint_test.rb:192 `test_add_unique_constraint_with_columns_and_using_index`:
// Rails raises `ArgumentError` ("Cannot specify both column_name and :using_index options")
// for `add_unique_constraint :sections, [:position], using_index: "unique_index"`. loco-orm
// promotes an index with its own call, `add_unique_constraint_using_index(table, index)`,
// which takes no columns; the builder of the columns form has no `using_index`, so the mix
// does not compile.

use loco_orm::migrate::Schema;

fn main() {
    let mut s = Schema::new();
    s.add_unique_constraint("sections", ["position"])
        .using_index("unique_index");
}

// probe-expects: E0599
