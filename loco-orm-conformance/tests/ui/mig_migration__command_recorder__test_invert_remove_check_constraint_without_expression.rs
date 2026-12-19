// command_recorder_test.rb: `remove_check_constraint :dogs, name: "x"` has no expression and
// is irreversible in Rails. `Schema::remove_check_constraint(table, name, sql)` requires the expression.

use loco_orm::migrate::Schema;

fn main() {
    let mut s = Schema::new();
    s.remove_check_constraint("dogs", "x");
}
