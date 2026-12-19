// connection_management_test.rb:90: the leased connection (`lease_connection.select_all(.., async: true)`) cancels its async query when the middleware unwinds. there is no ambient connection to lease (D61): a connection is a value the caller holds (`Db`, `Transaction`), released when it is dropped, so there is nothing for a request middleware to clear and no `lease_connection` on a model.

use loco_orm_conformance::models::Post;
use loco_orm_conformance::prelude::*;

fn main() {
    let _ = Post::lease_connection();
}

// probe-expects: E0599
