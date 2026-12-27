//! `adapters/postgresql/bytea_test.rb`, the `deferred(oracle-trace)` rows that loco-orm can ask
//! (unit XN, D3300). `test_type_cast_binary_converts_the_encoding` asserts Ruby `String#encoding`
//! names (`UTF-8`, `ASCII-8BIT`) and has no counterpart: a Rust `String` is always UTF-8 and a
//! `Vec<u8>` carries no encoding. `test_type_cast_binary_value` and `test_type_case_nil` ask the
//! attribute type to deserialize; here the value is written and read back through the model.
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::reflect::Reflect;
use loco_orm_conformance::ar::assoc::s2::rails_type;
use loco_orm_conformance::mig::{Mig, Sym};
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;

#[model(table_name = "bytea_data_type")]
pub struct ByteaDataType {
    pub id: Id<ByteaDataType>,
    pub payload: Option<Vec<u8>>,
    pub serialized: Option<Vec<u8>>,
}

async fn setup(cx: &Cx) {
    raw::execute(
        "CREATE TABLE bytea_data_type (id bigserial PRIMARY KEY, payload bytea, serialized bytea)",
    )
    .run()
    .on(cx.db())
    .await
    .unwrap();
}

#[tokio::test]
async fn adapters__postgresql__bytea__test_column() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("bytea_data_type", |t| {
            t.id();
            t.binary("payload").null();
            t.binary("serialized").null();
        });
    })
    .await
    .unwrap();
    let column = m.db().schema().column("bytea_data_type", "payload").await;
    let column = column.unwrap();
    // `@column.is_a?(PostgreSQLColumn)`: the column exists.
    check("L30", &column.is_some());
    check("L31", &Sym::new(rails_type(column.unwrap().ty)));
}

#[tokio::test]
async fn adapters__postgresql__bytea__test_binary_columns_are_limitless_the_upper_limit_is_one_gb()
{
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("limited", |t| {
            t.binary("data").limit(100_000);
        });
    })
    .await
    .unwrap();
    let column = m.catalog().column("limited", "data").await;
    check("L35", &column.map(|c| c.sql_type));
    let r = m
        .apply(|s| {
            s.create_table("too_big", |t| {
                t.binary("data").limit(u32::MAX);
            });
        })
        .await;
    check_err("L36", &r);
}

#[tokio::test]
async fn adapters__postgresql__bytea__test_read_value() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    raw::execute("insert into bytea_data_type (payload) VALUES ('\u{1f}')")
        .run()
        .on(cx.db())
        .await
        .unwrap();
    let record = ByteaDataType::first().on(cx.db()).await.unwrap().unwrap();
    check("L62", &record.payload);
    record.delete().on(cx.db()).await.unwrap();
}

#[tokio::test]
async fn adapters__postgresql__bytea__test_read_nil_value() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    raw::execute("insert into bytea_data_type (payload) VALUES (null)")
        .run()
        .on(cx.db())
        .await
        .unwrap();
    let record = ByteaDataType::first().on(cx.db()).await.unwrap().unwrap();
    check("L69", &record.payload);
    record.delete().on(cx.db()).await.unwrap();
}

#[tokio::test]
async fn adapters__postgresql__bytea__test_write_value() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    let record = ByteaDataType::new()
        .set(ByteaDataType::payload, Some(vec![0x1f]))
        .create()
        .on(cx.db())
        .await
        .unwrap();
    // `assert_not_predicate record, :new_record?`: the create returned a stored row.
    check(
        "L76",
        &ByteaDataType::find(record.id).on(cx.db()).await.is_ok(),
    );
    check("L77", &record.payload);
}

#[tokio::test]
async fn adapters__postgresql__bytea__test_write_binary() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    let data = std::fs::read(loco_orm_conformance::oracle::root().join("tests/assets/example.log"))
        .unwrap();
    check("L100", &(data.len() > 1));
    let record = ByteaDataType::new()
        .set(ByteaDataType::payload, Some(data))
        .create()
        .on(cx.db())
        .await
        .unwrap();
    check(
        "L102",
        &ByteaDataType::find(record.id).on(cx.db()).await.is_ok(),
    );
    check("L103", &record.payload);
    check(
        "L104",
        &ByteaDataType::filter(ByteaDataType::id.eq(record.id))
            .first()
            .on(cx.db())
            .await
            .unwrap()
            .unwrap()
            .payload,
    );
}

#[tokio::test]
async fn adapters__postgresql__bytea__test_write_nil() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    let record = ByteaDataType::new()
        .set(ByteaDataType::payload, None)
        .create()
        .on(cx.db())
        .await
        .unwrap();
    check(
        "L109",
        &ByteaDataType::find(record.id).on(cx.db()).await.is_ok(),
    );
    check("L110", &record.payload);
    check(
        "L111",
        &ByteaDataType::filter(ByteaDataType::id.eq(record.id))
            .first()
            .on(cx.db())
            .await
            .unwrap()
            .unwrap()
            .payload,
    );
}

#[tokio::test]
async fn adapters__postgresql__bytea__test_type_cast_binary_value() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    // `@type.deserialize(data)` of binary data is the same bytes: stored and read back.
    let record = ByteaDataType::new()
        .set(ByteaDataType::payload, Some(vec![0x1f, 0x8b]))
        .create()
        .on(cx.db())
        .await
        .unwrap();
    let stored = ByteaDataType::find(record.id).on(cx.db()).await.unwrap();
    check("L51", &stored.payload);
}

#[tokio::test]
async fn adapters__postgresql__bytea__test_type_case_nil() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    let record = ByteaDataType::new()
        .set(ByteaDataType::payload, None)
        .create()
        .on(cx.db())
        .await
        .unwrap();
    let stored = ByteaDataType::find(record.id).on(cx.db()).await.unwrap();
    check("L55", &stored.payload);
}
