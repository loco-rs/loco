// query_logs_test.rb:267 `connection.execute "select 1 as '\xFF'"`: SQL text with an invalid UTF-8 byte reaches
// the adapter. SQL text is a `&str`/`String`, valid UTF-8 by construction, so bytes are not accepted as SQL.

use loco_orm::raw;

fn main() {
    let _ = raw::execute(b"select 1 as '\xFF'");
}
