// A unique constraint over columns has no `using_index`: Rails' "Cannot specify both
// column_name and :using_index options" cannot be written (`add_unique_constraint_using_index`
// is its own call).
use loco_orm::migrate::Schema;

fn main() {
    let mut s = Schema::new();
    s.add_unique_constraint("sections", ["position"])
        .using_index("unique_index");
}

// probe-expects: E0599
