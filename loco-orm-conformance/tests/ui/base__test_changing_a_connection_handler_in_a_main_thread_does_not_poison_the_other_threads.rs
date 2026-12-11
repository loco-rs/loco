// base_test.rb:1750: `klass.connection_handler = orig_handler` swapped in one thread while another keeps its own. The handler is the `Registry` a program builds and passes by value; there is no
// ambient, per-thread handler to assign, so a runtime setter does not exist.

use loco_orm::Registry;

fn main() {
    let registry = Registry::new();
    registry.set_connection_handler(Registry::new());
}
// probe-expects: E0599
