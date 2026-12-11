// base_test.rb:1719: a thread overrides `klass.connection_handler = new_handler` while the others keep the original. The handler is the `Registry` a program builds and passes by value; there is no
// ambient, per-thread handler to assign, so a runtime setter does not exist.

use loco_orm::Registry;

fn main() {
    let registry = Registry::new();
    registry.set_connection_handler(Registry::new());
}
// probe-expects: E0599
