// command_recorder_test.rb: `drop_table :musics, :artists do |t| .. end`. `drop_table_with`
// takes one table name and the definition closure.

use loco_orm::migrate::Schema;

fn main() {
    let mut s = Schema::new();
    s.drop_table_with("musics", "artists", |t| {
        t.string("name");
    });
}
