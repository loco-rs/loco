//! `adapters/postgresql/datatype_test.rb`, the `oid` rows (D3203): an `oid` column reads back and
//! takes a value past `i32::MAX` (it is an unsigned 32-bit number).
use loco_orm::pg::Oid;
use loco_orm::raw;
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;

/// Table `postgresql_oids`; the generated skeleton leaves `obj_id` unmapped.
#[model(table_name = "postgresql_oids")]
pub struct PostgresqlOid {
    pub id: Id<PostgresqlOid>,
    pub obj_id: Oid,
}
loco_orm_conformance::ser_model!(PostgresqlOid);

/// `PostgresqlDataTypeTest#setup`: `INSERT INTO postgresql_oids (id, obj_id) VALUES (1, 1234)`.
async fn first_oid(tx: &loco_orm::Transaction<'_>) -> PostgresqlOid {
    raw::execute("INSERT INTO postgresql_oids (id, obj_id) VALUES (1, 1234)")
        .run()
        .on(tx)
        .await
        .unwrap();
    PostgresqlOid::find(1).on(tx).await.unwrap()
}

#[tokio::test]
async fn adapters__postgresql__datatype__test_oid_values() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    check("L55", &i64::from(first_oid(&tx).await.obj_id.0));
}

#[tokio::test]
async fn adapters__postgresql__datatype__test_update_oid() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let first = first_oid(&tx).await;
    let saved = first
        .change()
        .set(PostgresqlOid::obj_id, Oid(2_147_483_648))
        .update()
        .on(&tx)
        .await;
    check("L61", &saved.is_ok());
    let reloaded = PostgresqlOid::find(1).on(&tx).await.unwrap();
    check("L62", &reloaded);
    check("L63", &i64::from(reloaded.obj_id.0));
}
