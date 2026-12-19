//! D778: the public quoting surface, and a round trip of each quoted literal through both dialects.

use loco_orm::error::Dialect;
use loco_orm::raw::quoting::*;
use loco_orm::types::Bind;
use loco_orm::{Db, Decimal};

fn dec(s: &str) -> Decimal {
    s.parse().unwrap()
}

#[test]
fn quoting_surface() {
    for d in [Dialect::Sqlite, Dialect::Postgres] {
        assert_eq!(quote_string("'"), "''");
        assert_eq!(quote_column_name("hel\"lo"), "\"hel\"\"lo\"");
        assert_eq!(quote_table_name("foo.bar"), "\"foo\".\"bar\"");
        // Rails' `test_quote_table_name` asserts `quote_column_name` here: one identifier, the
        // dot is not a schema separator and the quote is doubled.
        assert_eq!(quote_column_name("hel\"lo.wol\\d"), "\"hel\"\"lo.wol\\d\"");
        assert_eq!(quote(&Bind::F64(f64::NAN), d).unwrap(), "'NaN'");
        assert_eq!(quote(&Bind::F64(f64::INFINITY), d).unwrap(), "'Infinity'");
        assert_eq!(
            quote(&Bind::F64(f64::NEG_INFINITY), d).unwrap(),
            "'-Infinity'"
        );
        assert_eq!(quote(&Bind::I64(42), d).unwrap(), "42");
        assert_eq!(quote(&Bind::Decimal(dec("4.2")), d).unwrap(), "4.2");
        assert_eq!(quote_rational(3, 4), "3/4");
        let t = chrono::NaiveTime::from_hms_micro_opt(12, 30, 0, 999_999).unwrap();
        assert_eq!(
            quote(&Bind::Time(t), d).unwrap(),
            "'2000-01-01 12:30:00.999999'"
        );
    }
    assert_eq!(quote(&Bind::Bool(true), Dialect::Sqlite).unwrap(), "TRUE");
    assert_eq!(quote(&Bind::Bool(true), Dialect::Postgres).unwrap(), "TRUE");
    assert!(matches!(
        type_cast(Bind::Bool(true), Dialect::Sqlite),
        Bind::I64(1)
    ));
    assert!(matches!(
        type_cast(Bind::Bool(false), Dialect::Sqlite),
        Bind::I64(0)
    ));
    assert!(matches!(
        type_cast(Bind::Bool(true), Dialect::Postgres),
        Bind::Bool(true)
    ));
    assert!(matches!(
        type_cast(Bind::Decimal(dec("4.2")), Dialect::Sqlite),
        Bind::F64(f) if (f - 4.2).abs() < 1e-12
    ));
}

#[test]
fn wide_integers() {
    let max = i128::from(i64::MAX);
    assert_eq!(
        quote_integer(max, Dialect::Postgres, true).unwrap(),
        "9223372036854775807"
    );
    assert_eq!(
        quote_integer(-max - 1, Dialect::Postgres, true).unwrap(),
        "-9223372036854775808"
    );
    assert!(quote_integer(max + 1, Dialect::Postgres, true).is_err());
    assert!(quote_integer(-max - 2, Dialect::Postgres, true).is_err());
    assert_eq!(
        quote_integer(max + 1, Dialect::Postgres, false).unwrap(),
        "9223372036854775808"
    );
    assert_eq!(
        quote_integer(max + 1, Dialect::Sqlite, true).unwrap(),
        "9223372036854775808"
    );
}

async fn round_trip(db: &Db, d: Dialect) {
    for v in [
        Bind::F64(f64::NAN),
        Bind::F64(f64::INFINITY),
        Bind::F64(f64::NEG_INFINITY),
    ] {
        let lit = quote(&v, d).unwrap();
        let sql = if d == Dialect::Postgres {
            format!("SELECT {lit}::float8")
        } else {
            format!("SELECT CAST({lit} AS REAL)")
        };
        let rs = loco_orm::raw::exec_query(&sql).run().on(db).await;
        assert!(rs.is_ok(), "{sql}: {rs:?}");
    }
    let lit = quote_string("it's");
    let rs = loco_orm::raw::exec_query(&format!("SELECT '{lit}'"))
        .run()
        .on(db)
        .await
        .unwrap();
    assert_eq!(rs.len(), 1);
}

#[tokio::test]
async fn sqlite_literals_are_valid_sql() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    round_trip(&db, Dialect::Sqlite).await;
}

#[tokio::test]
async fn postgres_literals_are_valid_sql() {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ORM_PG_URL not set; skipped");
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    round_trip(&db, Dialect::Postgres).await;
}
