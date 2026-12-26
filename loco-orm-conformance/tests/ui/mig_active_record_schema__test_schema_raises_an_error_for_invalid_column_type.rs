// active_record_schema_test.rb:85 `t.unknown :color` raises `NoMethodError`. loco-orm's column
// types are a closed set of builder methods, so the unknown type does not compile.

use loco_orm::migrate::Schema;

fn main() {
    let mut s = Schema::new();
    s.create_table("vegetables", |t| {
        t.unknown("color");
    });
}
// probe-expects: E0599
