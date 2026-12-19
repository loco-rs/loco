//! Deferred audit XC (D1834): the *reflected* column type Rails asserts in `test_column` for the
//! domain and composite families (`adapters/postgresql/{domain,composite}_test.rb`). The earlier
//! ports read `information_schema` by hand; these read the ORM's own `db.schema().table(..)`, which
//! is what a caller sees. A domain is reported under its own name (`custom_money`, reading as the
//! base type), a composite under its type name with no logical type. PostgreSQL only.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[tokio::test]
async fn domain_and_composite_columns_report_their_own_type_names() {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    for s in [
        "DROP TABLE IF EXISTS xc_rt",
        "DROP DOMAIN IF EXISTS xc_custom_money",
        "DROP TYPE IF EXISTS xc_full_address",
        "CREATE DOMAIN xc_custom_money AS numeric(15,2)",
        "CREATE TYPE xc_full_address AS (city varchar(90), street varchar(90))",
        "CREATE TABLE xc_rt (id bigserial PRIMARY KEY, price xc_custom_money, address xc_full_address, \
         obj_id oid, many xc_custom_money[])",
    ] {
        raw::execute(s).run().on(&db).await.unwrap();
    }
    let t = db.schema().table("xc_rt").await.unwrap().unwrap();
    let col = |n: &str| t.columns.iter().find(|c| c.name == n).unwrap().clone();

    // domain_test#test_column: type :decimal, sql_type = the domain, not an array.
    let price = col("price");
    assert_eq!(price.sql_type, "xc_custom_money");
    assert!(!price.array);
    assert_eq!(
        format!("{:?}", price.ty),
        "Numeric",
        "a domain reads as its base type"
    );
    assert_eq!((price.precision, price.scale), (Some(15), Some(2)));

    // composite_test#test_column: no logical type, sql_type = the composite's name, not an array.
    let address = col("address");
    assert_eq!(address.sql_type, "xc_full_address");
    assert!(!address.array);
    assert!(
        format!("{:?}", address.ty).contains("Other"),
        "a composite has no logical type: {:?}",
        address.ty
    );

    // datatype_test: an oid column.
    assert_eq!(col("obj_id").sql_type, "oid");
    // An array of a domain stays an array.
    assert!(col("many").array);

    raw::execute("DROP TABLE xc_rt")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("DROP DOMAIN xc_custom_money")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("DROP TYPE xc_full_address")
        .run()
        .on(&db)
        .await
        .unwrap();
}
