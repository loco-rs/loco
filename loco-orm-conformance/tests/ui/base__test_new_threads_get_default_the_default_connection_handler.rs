// base_test.rb:1735: `klass.default_connection_handler` in a new thread. loco-orm has no process-wide handler to fall back to: a
// spawned task has no scope until it is given a `Db` or `Registry`, and a `Registry` holds no other as its default.

use loco_orm::Registry;

fn main() {
    let registry = Registry::new();
    registry.set_connection_handler(Registry::new());
}
// probe-expects: E0599
