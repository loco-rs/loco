// postgresql_adapter_test.rb:581 `@connection.send(:log, nil) { @connection.execute(nil) }` raises `TypeError`.
// A statement is text: `nil` is not a `&str`, so executing nothing is a type error.

fn probe() {
    let _ = loco_orm::raw::execute(None::<&str>);
}

fn main() {}
// probe-expects: E0277
