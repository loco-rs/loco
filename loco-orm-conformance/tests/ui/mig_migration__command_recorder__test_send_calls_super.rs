// migration/command_recorder_test.rb:20 `@recorder.send(:non_existing_method, :horses)` raises
// NoMethodError. A recorder is a typed `Schema`: a method that does not exist does not compile.

use loco_orm::migrate::Schema;

fn main() {
    let mut s = Schema::new();
    s.non_existing_method("horses");
}
// probe-expects: E0599
