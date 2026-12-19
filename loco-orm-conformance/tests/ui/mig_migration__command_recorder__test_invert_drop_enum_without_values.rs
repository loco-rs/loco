// command_recorder_test.rb:582: `drop_enum :color` without values is irreversible in Rails.
// `Schema::drop_enum(name, values)` requires the values, so it does not compile.

use loco_orm::migrate::Schema;

fn main() {
    let mut s = Schema::new();
    s.drop_enum("color");
}
