use loco_orm::migrate::prelude::*;
// Rails `remove_index(:people, coulmn: :last_name)` raises ArgumentError at run time;
// here options are typed flags, so a misspelled option carrying a value is a type
// error (`if_exists` takes no argument).
fn up(s: &mut Schema) {
    s.remove_index("people", "last_name").if_exists("last_name");
}
fn main() {}
// probe-expects: E0599
