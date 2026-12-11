// migration/command_recorder_test.rb:361 `inverse_of :remove_index, [:table, { column: [:one, :two],
// options: true }]` keeps an unknown option (`options: true`) on the inverse `add_index`. The index
// builder has no unknown options, so naming one does not compile.

use loco_orm::migrate::Schema;

fn main() {
    let mut s = Schema::new();
    s.remove_index("table", ["one", "two"]).options(true);
}
// probe-expects: E0599
