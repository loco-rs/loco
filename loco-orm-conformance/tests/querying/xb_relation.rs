//! `relation_test.rb`, rows XB took over.

use loco_orm_conformance::models::Comment;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn relation__test_skip_preloading_after_arel_has_been_generated() {
    let cx = Cx::new(&[]).await;
    // `relation.arel` then `relation.skip_preloading!`: the statement is written, then the loads are dropped.
    let query = Comment::query();
    let sql = query.to_sql(cx.db().dialect());
    let _kept = query.unloaded();
    loco_orm_conformance::oracle::check_held("L450", &["assert_nothing_raised"], sql.is_ok());
}
