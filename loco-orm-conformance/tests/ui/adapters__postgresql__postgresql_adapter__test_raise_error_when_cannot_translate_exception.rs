// postgresql_adapter_test.rb:581 `@connection.send(:log, nil) { @connection.execute(nil) }`: Rails raises `TypeError`
// for a nil statement. Here a statement is a `&str`; `None` is a type error rustc reports, and no runtime path
// ever sees a missing statement.

use loco_orm::raw;

fn main() {
    let _ = raw::execute(None);
}
