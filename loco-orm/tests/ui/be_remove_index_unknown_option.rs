use loco_orm::migrate::prelude::*;

// Rails `remove_index(:people, coulmn: :last_name)` raises ArgumentError at run time;
// here an unknown option is a method that does not exist.
fn up(s: &mut Schema) {
    s.remove_index("people", "last_name").coulmn("last_name");
}

fn main() {}
// probe-expects: E0599
