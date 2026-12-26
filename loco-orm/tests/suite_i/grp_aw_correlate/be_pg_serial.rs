//! `serial?` the way Rails reads it (`adapters/postgresql/serial_test.rb`): a column is serial
//! only when its default draws from the sequence `serial` would have named (`<table>_<column>_seq`,
//! cut to 63 bytes); a column drawing from any other sequence is not. PostgreSQL only.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

async fn flags(db: &Db, table: &str) -> Vec<(String, String, bool)> {
    db.schema()
        .table(table)
        .await
        .unwrap()
        .unwrap()
        .columns
        .iter()
        .map(|c| (c.name.clone(), c.sql_type.clone(), c.serial))
        .collect()
}

#[tokio::test]
async fn serial_is_decided_by_the_sequence_name() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("be_pg_serial: ORM_PG_URL is not set; skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    let long = "long_table_name_to_test_sequence_name_detection_for_serial_cols";
    for sql in [
        "DROP TABLE IF EXISTS bps_serials, bps_big, bps_foo_bar, bps_foo".to_string(),
        format!("DROP TABLE IF EXISTS {long}"),
        // test_serial_column / test_not_serial_column
        "CREATE TABLE bps_serials (seq serial, serials_id integer DEFAULT nextval('bps_serials_seq_seq'))"
            .to_string(),
        // test_bigserial_column / test_not_bigserial_column
        "CREATE TABLE bps_big (seq bigserial, serials_id bigint DEFAULT nextval('bps_big_seq_seq'))"
            .to_string(),
        // CollidedSequenceNameTest: foo_bar.baz_id and foo.bar_id name `foo_bar_baz_id_seq` vs `foo_bar_id_seq`
        "CREATE TABLE bps_foo_bar (baz_id serial)".to_string(),
        "CREATE TABLE bps_foo (bar_id serial, bar_baz_id bigserial)".to_string(),
        // LongerSequenceNameDetectionTest: names over 63 bytes are cut by Postgres.
        format!("CREATE TABLE {long} (seq serial, bigseq bigserial)"),
    ] {
        raw::execute(&sql).run().on(&db).await?;
    }
    assert_eq!(
        flags(&db, "bps_serials").await,
        [
            ("seq".into(), "integer".into(), true),
            ("serials_id".into(), "integer".into(), false)
        ]
    );
    assert_eq!(
        flags(&db, "bps_big").await,
        [
            ("seq".into(), "bigint".into(), true),
            ("serials_id".into(), "bigint".into(), false)
        ]
    );
    assert!(flags(&db, "bps_foo").await.iter().all(|c| c.2));
    assert!(flags(&db, long).await.iter().all(|c| c.2));
    for t in ["bps_serials", "bps_big", "bps_foo_bar", "bps_foo", long] {
        raw::execute(&format!("DROP TABLE {t}"))
            .run()
            .on(&db)
            .await?;
    }
    Ok(())
}
