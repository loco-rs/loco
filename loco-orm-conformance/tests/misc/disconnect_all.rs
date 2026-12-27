//! `active_record_test.rb` `.disconnect_all! closes all connections` (D2940): every pool of the registry is flushed; the next statement
//! opens a new connection. `connected?` is "the pool has an open connection".
use loco_orm::{Base, Registry, ShardKey};
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn active_record__test_disconnect_all_closes_all_connections() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let db = cx.db().clone();
    let reg = Registry::new().connect(Base("ActiveRecord::Base"), ShardKey::DEFAULT, db.clone());
    let connected = || reg.connected(Base("ActiveRecord::Base"), ShardKey::DEFAULT);
    drop(db.acquire().await.unwrap());
    check("L11", &connected());
    reg.disconnect_all().await;
    check("L14", &!connected());
    drop(db.acquire().await.unwrap());
    check("L17", &connected());
}
