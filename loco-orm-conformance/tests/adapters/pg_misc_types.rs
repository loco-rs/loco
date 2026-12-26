//! `adapters/postgresql/{integer,numbers,partitions}_test.rb` (D2732): a `bigint` default past 32 bits, the `column.type` of
//! `REAL` / `DOUBLE PRECISION`, and a partitioned table that `table_exists?` finds.
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;
use serde_json::json;

/// `PgInteger`, table `pg_integers`.
#[model(table_name = "pg_integers")]
pub struct PgInteger {
    pub id: Id<PgInteger>,
    pub quota: Option<i64>,
}

#[tokio::test]
async fn adapters__postgresql__integer__test_schema_properly_respects_bigint_ranges() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    m.execute("DROP TABLE IF EXISTS pg_integers").await.unwrap();
    m.apply(|s| {
        s.create_table("pg_integers", |t| {
            t.id();
            t.bigint("quota").default(2_147_483_648_i64);
        });
    })
    .await
    .unwrap_or_else(|e| panic!("pg_integers: {e}"));
    // `PgInteger.new.quota`: the default the column carries, read as an integer.
    let quota: Option<i64> = m
        .db()
        .schema()
        .columns("pg_integers")
        .await
        .unwrap()
        .iter()
        .find(|c| c.name == "quota")
        .and_then(|c| c.default_text().and_then(|d| d.parse().ok()));
    check("L25#0", &quota);
    // The database fills a row with it, and the typed model reads it whole.
    m.execute("INSERT INTO pg_integers DEFAULT VALUES")
        .await
        .unwrap();
    let row = PgInteger::query().first().on(m.db()).await.unwrap();
    check("L25#0", &row.unwrap().quota);
    m.execute("DROP TABLE pg_integers").await.unwrap();
}

#[tokio::test]
async fn adapters__postgresql__numbers__test_data_type() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    m.execute("DROP TABLE IF EXISTS postgresql_numbers")
        .await
        .unwrap();
    m.execute("CREATE TABLE postgresql_numbers (id serial primary key, single REAL, double DOUBLE PRECISION)")
        .await
        .unwrap();
    let columns = m.db().schema().columns("postgresql_numbers").await.unwrap();
    let sym = |name: &str| json!({ "__sym": columns.iter().find(|c| c.name == name).map(loco_orm::reflect::DbColumn::rails_type) });
    check("L21", &sym("single"));
    check("L22", &sym("double"));
    m.execute("DROP TABLE postgresql_numbers").await.unwrap();
}

#[tokio::test]
async fn adapters__postgresql__partitions__test_partitions_table_exists() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    m.execute("DROP TABLE IF EXISTS partitioned_events")
        .await
        .unwrap();
    m.apply(|s| {
        s.create_table("partitioned_events", |t| {
            t.options("partition by range (issued_at)");
            t.timestamp("issued_at");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("partitioned_events: {e}"));
    check(
        "L23",
        &m.db()
            .schema()
            .table_exists("partitioned_events")
            .await
            .unwrap(),
    );
    m.execute("DROP TABLE partitioned_events").await.unwrap();
}
