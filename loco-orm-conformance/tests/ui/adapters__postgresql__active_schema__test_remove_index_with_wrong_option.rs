// postgresql/active_schema_test.rb:111 `remove_index(:people, coulmn: :last_name)` raises `ArgumentError`
// (an option nobody knows). `remove_index` takes the columns and returns an `IndexBuilder`, which has
// no `coulmn` option: the misspelling does not compile.

use loco_orm::migrate::Schema;

fn drop(schema: &mut Schema) {
    schema.remove_index("people", "last_name").coulmn("last_name");
}

fn main() {}
// probe-expects: E0599
