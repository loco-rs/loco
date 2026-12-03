//! `arel/visitors/sqlite_test.rb`: nodes compiled by the SQLite visitor.

use loco_orm_conformance::arel::User;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn arel__visitors__sqlite__test_does_not_support_locking() {
    let cx = Cx::arel().await;
    // Rails compiles the lock to `""` on SQLite and `FOR UPDATE` on PostgreSQL. loco-orm
    // refuses the lock on SQLite (`Error::Unsupported`), so the result is not unwrapped.
    let (_rows, sql) = capture(User::query().for_update().all(cx.db())).await;
    check_sql("L25", &sql);
}
