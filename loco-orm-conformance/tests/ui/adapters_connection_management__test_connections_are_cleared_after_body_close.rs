// connection_management_test.rb:47: `body.close` runs the middleware that clears the thread's leased connection; then `active_connections?(:all)` is false. there is no ambient connection to lease (D61): a connection is a value the caller holds (`Db`, `Transaction`), released when it is dropped, so there is nothing for a request middleware to clear and no `lease_connection` on a model.

use loco_orm_conformance::models::Post;
use loco_orm_conformance::prelude::*;

fn main() {
    let _ = Post::lease_connection();
}

// probe-expects: E0599
