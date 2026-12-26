// command_recorder_test.rb:582: `drop_enum :color` and `drop_enum :color, if_exists: true`
// without values are irreversible in Rails. Both methods here require the values, so neither
// call compiles.

use loco_orm::migrate::Schema;

fn main() {
    let mut s = Schema::new();
    s.drop_enum("color");
    s.drop_enum_if_exists("color");
}
