// command_recorder_test.rb: `drop_table :musics, :artists, if_exists: true`. `drop_table`
// takes exactly one table name and no options.

use loco_orm::migrate::Schema;

fn main() {
    let mut s = Schema::new();
    s.drop_table("musics", "artists", true);
}
