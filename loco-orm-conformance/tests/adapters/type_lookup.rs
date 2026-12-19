//! `connection_adapters/type_lookup_test.rb` (D2719): SQLite looks a column up by its declared type string
//! (PostgreSQL by OID, so Rails skips the file there); `sqlite_lookup_type` is the string-to-type map.
use loco_orm::reflect::sqlite_lookup_type;
use loco_orm_conformance::mig::Sym;
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;

/// `assert_lookup_type :type, lookup` for each `lookups`: the type symbol the string maps to.
async fn lookups(lookups: &[&str]) {
    // Rails wraps the class in `unless current_adapter?(:PostgreSQLAdapter)`: PostgreSQL looks types up by OID.
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    for (i, lookup) in lookups.iter().enumerate() {
        let found = sqlite_lookup_type(lookup).map(Sym::new);
        check(&format!("L102#{i}"), &found);
    }
}

#[tokio::test]
async fn connection_adapters__type_lookup__test_boolean_types() {
    lookups(&["boolean", "BOOLEAN"]).await;
}

#[tokio::test]
async fn connection_adapters__type_lookup__test_string_types() {
    lookups(&[
        "char",
        "varchar",
        "VARCHAR",
        "varchar(255)",
        "character varying",
    ])
    .await;
}

#[tokio::test]
async fn connection_adapters__type_lookup__test_binary_types() {
    lookups(&["binary", "BINARY", "blob", "BLOB"]).await;
}

#[tokio::test]
async fn connection_adapters__type_lookup__test_text_types() {
    lookups(&["text", "TEXT", "clob", "CLOB"]).await;
}

#[tokio::test]
async fn connection_adapters__type_lookup__test_date_types() {
    lookups(&["date", "DATE"]).await;
}

#[tokio::test]
async fn connection_adapters__type_lookup__test_time_types() {
    lookups(&["time", "TIME"]).await;
}

#[tokio::test]
async fn connection_adapters__type_lookup__test_datetime_types() {
    lookups(&["datetime", "DATETIME", "timestamp", "TIMESTAMP"]).await;
}

#[tokio::test]
async fn connection_adapters__type_lookup__test_decimal_types() {
    lookups(&[
        "decimal",
        "decimal(2,8)",
        "DECIMAL",
        "numeric",
        "numeric(2,8)",
        "NUMERIC",
        "number",
        "number(2,8)",
        "NUMBER",
    ])
    .await;
}

#[tokio::test]
async fn connection_adapters__type_lookup__test_float_types() {
    lookups(&["float", "FLOAT", "double", "DOUBLE"]).await;
}

#[tokio::test]
async fn connection_adapters__type_lookup__test_integer_types() {
    lookups(&["integer", "INTEGER", "tinyint", "smallint", "bigint"]).await;
}

#[tokio::test]
async fn connection_adapters__type_lookup__test_bigint_limit() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check("L87", &loco_orm::reflect::sqlite_lookup_limit("bigint"));
}

#[tokio::test]
async fn connection_adapters__type_lookup__test_decimal_without_scale() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    for (i, ty) in [
        "decimal(2)",
        "decimal(2,0)",
        "numeric(2)",
        "numeric(2,0)",
        "number(2)",
        "number(2,0)",
    ]
    .iter()
    .enumerate()
    {
        check(&format!("L94#{i}"), &sqlite_lookup_type(ty).map(Sym::new));
        let cast = loco_orm::reflect::sqlite_cast_decimal(ty, 2.1);
        // `assert_equal 2, cast`: a whole number.
        let whole = cast.and_then(|d| {
            d.fract()
                .is_zero()
                .then(|| d.trunc().to_string().parse::<i64>().ok())
                .flatten()
        });
        check(&format!("L95#{i}"), &whole);
    }
}
