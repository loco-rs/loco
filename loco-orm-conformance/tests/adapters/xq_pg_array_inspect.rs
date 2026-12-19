//! `adapters/postgresql/array_test.rb` `attribute_for_inspect` rows (D3603): an array column of a
//! new record reads `[1, 2, ..]`, never cut (Rails cuts only strings).
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::NewRow;
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;

#[model(table_name = "pg_arrays")]
pub struct XqPgArray {
    pub id: Id<XqPgArray>,
    pub ratings: Option<Vec<i32>>,
}

async fn setup(cx: &Cx) {
    raw::execute("CREATE TABLE pg_arrays (id bigserial PRIMARY KEY, ratings integer[])")
        .run()
        .on(cx.db())
        .await
        .unwrap();
}

async fn ratings(cx: &Cx, n: i32) -> String {
    setup(cx).await;
    let record = XqPgArray::new()
        .set(XqPgArray::ratings, Some((1..=n).collect()))
        .unsaved(cx.db())
        .await
        .unwrap();
    record.attribute_inspect(XqPgArray::ratings)
}

#[tokio::test]
async fn adapters__postgresql__array__test_attribute_for_inspect_for_array_field() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    check("L243", &ratings(&cx, 10).await);
}

#[tokio::test]
async fn adapters__postgresql__array__test_attribute_for_inspect_for_array_field_for_large_array() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    check("L248", &ratings(&cx, 11).await);
}
