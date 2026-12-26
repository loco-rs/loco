// postgresql_adapter_test.rb:581 `@connection.send(:log, nil) { @connection.execute(nil) }` raises `TypeError` ("no implicit
// conversion of nil into String"). A statement is a `&str`: there is no `nil` to hand `raw::execute`, so the input does not compile.

fn run() {
    let _ = loco_orm::raw::execute(None);
}

fn main() {}
// probe-expects: E0308
