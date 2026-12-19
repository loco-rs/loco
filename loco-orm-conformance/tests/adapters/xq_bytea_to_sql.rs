//! `adapters/postgresql/bytea_test.rb` `via_to_sql` rows (D3610): the inline SQL of a query that
//! compares a `bytea` column (`to_sql_inline`) runs as it is and finds the row, also after another
//! connection turned `standard_conforming_strings` off.
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;

#[model(table_name = "bytea_data_type")]
pub struct XqBytea {
    pub id: Id<XqBytea>,
    pub payload: Option<Vec<u8>>,
}

/// `"'\u001F\\"`.
const DATA: &[u8] = b"'\x1f\\";

async fn via_to_sql(cx: &Cx) -> Vec<Vec<String>> {
    XqBytea::new()
        .set(XqBytea::payload, Some(DATA.to_vec()))
        .create()
        .on(cx.db())
        .await
        .unwrap();
    let sql = XqBytea::filter(XqBytea::payload.eq(DATA.to_vec()))
        .select_partial(XqBytea::payload)
        .to_sql_inline(cx.db().dialect())
        .unwrap();
    raw::query::<(Vec<u8>,)>(&sql)
        .all()
        .on(cx.db())
        .await
        .unwrap()
        .into_iter()
        .map(|(payload,)| vec![String::from_utf8(payload).unwrap()])
        .collect()
}

async fn setup(cx: &Cx) {
    raw::execute("CREATE TABLE bytea_data_type (id bigserial PRIMARY KEY, payload bytea)")
        .run()
        .on(cx.db())
        .await
        .unwrap();
}

#[tokio::test]
async fn adapters__postgresql__bytea__test_via_to_sql() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    check("L85", &via_to_sql(&cx).await);
}

#[tokio::test]
async fn adapters__postgresql__bytea__test_via_to_sql_with_complicating_connection() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    // `Thread.new { other_conn = lease_connection; other_conn.execute("SET ..") }`: the settings of
    // another connection, held while this test's statements run on their own; they must not change
    // how the inline SQL is written.
    let other = cx.db().acquire().await.unwrap();
    raw::execute("SET standard_conforming_strings = off")
        .run()
        .on(&other)
        .await
        .unwrap();
    raw::execute("SET escape_string_warning = off")
        .run()
        .on(&other)
        .await
        .unwrap();
    check("L85", &via_to_sql(&cx).await);
    drop(other);
}
