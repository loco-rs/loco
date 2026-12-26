// `change_table`'s `remove` returns nothing to put an option on: Rails' "Option if_exists will be
// ignored" cannot be written (`Schema::remove_column_if_exists` is the conditional form).
use loco_orm::migrate::Schema;

fn main() {
    let mut s = Schema::new();
    s.change_table("testings", |t| {
        t.remove("name").if_exists();
    });
}

// probe-expects: E0599
