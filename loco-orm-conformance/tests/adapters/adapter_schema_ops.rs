//! `adapter_test.rb` (D2727): `valid_type?`, `remove_index` with a name and a wrong column, `current_database`.
use loco_orm::raw::quoting::{native_database_types, valid_type};
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::{check_equals_configured, check_err, rails_skipped};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn adapter__test_valid_column() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let dialect = cx.db().dialect();
    // The keys of Rails' `native_database_types`, written out: the adapter's own list would vouch for itself.
    let rails: &[&str] = match dialect {
        loco_orm::Dialect::Postgres => &[
            "primary_key",
            "string",
            "text",
            "integer",
            "bigint",
            "float",
            "decimal",
            "datetime",
            "timestamp",
            "timestamptz",
            "time",
            "date",
            "daterange",
            "numrange",
            "tsrange",
            "tstzrange",
            "int4range",
            "int8range",
            "binary",
            "boolean",
            "xml",
            "tsvector",
            "hstore",
            "inet",
            "cidr",
            "macaddr",
            "uuid",
            "json",
            "jsonb",
            "ltree",
            "citext",
            "point",
            "line",
            "lseg",
            "box",
            "path",
            "polygon",
            "circle",
            "bit",
            "bit_varying",
            "money",
            "interval",
            "oid",
            "enum",
        ],
        _ => &[
            "primary_key",
            "string",
            "text",
            "integer",
            "float",
            "decimal",
            "datetime",
            "time",
            "date",
            "binary",
            "boolean",
            "json",
        ],
    };
    // The table holds these names and no other.
    let same_table = native_database_types(dialect) == rails;
    for name in rails {
        check("L50", &(same_table && valid_type(dialect, name)));
        // `@connection.class.valid_type?`: the same table, read on the adapter's class.
        check("L51", &valid_type(dialect, name));
    }
}

#[tokio::test]
async fn adapter__test_invalid_column() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let dialect = cx.db().dialect();
    check("L56", &valid_type(dialect, "foobar"));
    check("L57", &valid_type(dialect, "foobar"));
}

async fn accounts_with_idx() -> Mig {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("accounts", |t| {
            t.id();
            t.integer("firm_id").null();
        });
        s.add_index("accounts", "firm_id").name("accounts_idx");
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    m
}

#[tokio::test]
async fn adapter__test_remove_index_when_name_and_wrong_column_name_specified() {
    if rails_skipped() {
        return;
    }
    let mut m = accounts_with_idx().await;
    let r = m
        .apply(|s| {
            s.remove_index("accounts", "wrong_column_name")
                .name("accounts_idx");
        })
        .await;
    check_err("L116", &r);
}

#[tokio::test]
async fn adapter__test_remove_index_when_name_and_wrong_column_name_specified_positional_argument()
{
    if rails_skipped() {
        return;
    }
    let mut m = accounts_with_idx().await;
    let r = m
        .apply(|s| {
            s.remove_index("accounts", "wrong_column_name")
                .name("accounts_idx");
        })
        .await;
    check_err("L127", &r);
}

#[tokio::test]
async fn adapter__test_current_database() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let name = cx.db().schema().current_database().await.unwrap();
    check_equals_configured("L136", &name, &loco_orm_conformance::db::pg_database_name());
}
