// adapter_prevent_writes_test.rb:66 (other adapters) `select_all("SELECT '\xC8'")` while preventing writes: the
// statement carries an invalid UTF-8 byte. SQL text is a `&str`/`String`, valid UTF-8 by construction, so bytes
// are not accepted as SQL.

use loco_orm::raw;

fn main() {
    let _ = raw::execute(b"SELECT '\xC8'");
}
