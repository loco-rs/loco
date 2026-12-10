//! `adapters/postgresql/array_test.rb`, the `change_column` rows (`change-table`).
use loco_orm::migrate::DefaultValue;
use loco_orm::reflect::{DbColumn, DbDefault, Reflect};
use loco_orm_conformance::ar::assoc::s2::rails_type;
use loco_orm_conformance::mig::{Mig, Sym};
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;

/// `setup`: `create_table "pg_arrays"` with a `tags` string array.
async fn with_table() -> Mig {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("pg_arrays", |t| {
            t.id();
            t.array("tags", |e| {
                e.string();
            })
            .null()
            .default(DefaultValue::sql("'{foo,bar}'"));
        });
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    m
}

/// `PgArray.reset_column_information; PgArray.columns_hash[name]`.
async fn column(m: &Mig, name: &str) -> DbColumn {
    m.db()
        .schema()
        .column("pg_arrays", name)
        .await
        .unwrap_or_else(|e| panic!("column: {e}"))
        .unwrap_or_else(|| panic!("no column {name}"))
}

/// `PgArray.column_defaults[name]` of an array column: the elements of its default.
fn array_default(c: &DbColumn) -> Option<Vec<String>> {
    c.default.as_ref().map(|d| match d {
        DbDefault::Literal(s) | DbDefault::Expression(s) => s
            .trim_matches(|ch| ch == '{' || ch == '}')
            .split(',')
            .filter(|p| !p.is_empty())
            .map(str::to_owned)
            .collect(),
    })
}

#[tokio::test]
async fn adapters__postgresql__array__test_change_column_with_array() {
    if rails_skipped() {
        return;
    }
    let mut m = with_table().await;
    m.apply(|s| {
        s.add_column("pg_arrays", "snippets", |c| {
            c.array(|e| {
                e.string();
            })
            .null()
            .default(DefaultValue::sql("'{}'"));
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_column: {e}"));
    m.apply(|s| {
        s.change_column("pg_arrays", "snippets", |c| {
            c.array(|e| {
                e.text();
            })
            .null()
            .default(DefaultValue::sql("'{}'"));
        });
    })
    .await
    .unwrap_or_else(|e| panic!("change_column: {e}"));
    let c = column(&m, "snippets").await;
    check("L110", &Sym::new(rails_type(c.ty)));
    check("L111", &array_default(&c));
    check("L112", &c.array);
}

#[tokio::test]
async fn adapters__postgresql__array__test_change_column_from_non_array_to_array() {
    if rails_skipped() {
        return;
    }
    let mut m = with_table().await;
    m.apply(|s| {
        s.add_column("pg_arrays", "snippets", |c| {
            c.string().null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_column: {e}"));
    m.apply(|s| {
        s.change_column("pg_arrays", "snippets", |c| {
            c.array(|e| {
                e.text();
            })
            .null()
            .default(DefaultValue::sql("'{}'"));
        })
        .using("string_to_array(\"snippets\", ',')");
    })
    .await
    .unwrap_or_else(|e| panic!("change_column: {e}"));
    let c = column(&m, "snippets").await;
    check("L122", &Sym::new(rails_type(c.ty)));
    check("L123", &array_default(&c));
    check("L124", &c.array);
}

#[tokio::test]
async fn adapters__postgresql__array__test_change_column_cant_make_non_array_column_to_array() {
    if rails_skipped() {
        return;
    }
    let mut m = with_table().await;
    m.apply(|s| {
        s.add_column("pg_arrays", "a_string", |c| {
            c.string().null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_column: {e}"));
    let r = m
        .apply(|s| {
            s.change_column("pg_arrays", "a_string", |c| {
                c.array(|e| {
                    e.string();
                })
                .null();
            });
        })
        .await;
    check_err("L129", &r);
}

#[tokio::test]
async fn adapters__postgresql__array__test_change_column_default_with_array() {
    if rails_skipped() {
        return;
    }
    let mut m = with_table().await;
    m.apply(|s| {
        s.change_default(
            "pg_arrays",
            "tags",
            DefaultValue::sql("'{foo,bar}'"),
            DefaultValue::sql("'{}'"),
        );
    })
    .await
    .unwrap_or_else(|e| panic!("change_column_default: {e}"));
    check("L140", &array_default(&column(&m, "tags").await));
}
