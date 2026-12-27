//! `scoping/default_scoping_test.rb`
//! `scope_composed_by_limit_and_then_offset_is_equal_to_scope_composed_by_offset_and_then_limit`
//! (D3610): Rails compares the two relations (their SQL, unloaded); the order the builder calls
//! come in does not change the statement.
use loco_orm::Model as _;
use loco_orm_conformance::models::Post;
use loco_orm_conformance::oracle::{check_passes, check_relation_sql};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn scoping__default_scoping__test_scope_composed_by_limit_and_then_offset_is_equal_to_scope_composed_by_offset_and_then_limit(
) {
    let cx = Cx::new(&["posts"]).await;
    let tx = cx.tx().await;
    let dialect = tx.dialect();
    let limit_offset = Post::query()
        .limit(3)
        .offset(2)
        .to_sql_inline(dialect)
        .unwrap();
    let offset_limit = Post::query()
        .offset(2)
        .limit(3)
        .to_sql_inline(dialect)
        .unwrap();
    check_relation_sql(
        "L527",
        &Sql {
            statements: vec![offset_limit.clone()],
            binds: vec![Vec::new()],
        },
    );
    check_passes("L527", limit_offset == offset_limit);
}
