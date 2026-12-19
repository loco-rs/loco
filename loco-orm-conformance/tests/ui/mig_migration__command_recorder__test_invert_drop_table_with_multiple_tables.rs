// command_recorder_test.rb:180: Rails accepts `drop_table :musics, :artists`. loco-orm's
// `Schema::drop_table(name)` takes one table, so the call does not compile.

use loco_orm::migrate::Schema;

fn main() {
    let mut s = Schema::new();
    s.drop_table("musics", "artists");
}
