// configurable_test.rb:29 `ActiveRecord::Encryption.on_encrypted_attribute_declared { |klass, name| .. }` is called when a class declares `encrypts :isbn`.
// `encrypts` is a field type, read when the struct compiles: there is no run-time declaration to subscribe to.

fn probe() {
    loco_orm::encryption::on_encrypted_attribute_declared(|_, _| {});
}

fn main() {}
// probe-expects: E0425
