//! `adapters/postgresql/array_test.rb`, the `change_column` rows (`change-table`).
use loco_orm::reflect::{DbColumn, DbDefault, Reflect};
use loco_orm::NewRow;
use loco_orm_conformance::ar::assoc::s2::rails_type;
use loco_orm_conformance::mig::{Mig, Sym};
use loco_orm_conformance::oracle::{known_gap, rails_skipped, Dialect as OracleDialect};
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
            .default(vec!["foo".to_owned(), "bar".to_owned()]);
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
            .default(Vec::<String>::new());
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
            .default(Vec::<String>::new());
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
            .default(Vec::<String>::new());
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
        s.change_column_default(
            "pg_arrays",
            "tags",
            vec!["foo".to_owned(), "bar".to_owned()],
            Vec::<String>::new(),
        );
    })
    .await
    .unwrap_or_else(|e| panic!("change_column_default: {e}"));
    check("L140", &array_default(&column(&m, "tags").await));
}

/// `setup`'s `create_table "pg_arrays"` as `array_test.rb` writes it: a `tags` string array
/// with `limit: 255` and an `ratings` integer array.
async fn with_rails_table() -> Mig {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("pg_arrays", |t| {
            t.id();
            t.array("tags", |e| {
                e.string().limit(255);
            })
            .null();
            t.array("ratings", |e| {
                e.integer();
            })
            .null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    m
}

#[tokio::test]
async fn adapters__postgresql__array__test_column() {
    if rails_skipped() {
        return;
    }
    let m = with_rails_table().await;
    let tags = column(&m, "tags").await;
    check("L40", &Sym::new(rails_type(tags.ty)));
    check("L41", &tags.rails_sql_type());
    check("L42", &tags.array);
    // `assert_not_predicate @type, :binary?`: a string array is not a binary type.
    check("L43", &(tags.ty != loco_orm::reflect::DbColumnType::Blob));
    let ratings = column(&m, "ratings").await;
    check("L46", &Sym::new(rails_type(ratings.ty)));
    check("L47", &ratings.array);
}

/// `PgArray` with the columns `test_default` and `test_default_strings` add.
#[model(table_name = "pg_arrays")]
struct PgArrayScore {
    pub id: Id<PgArrayScore>,
    pub score: Option<Vec<i32>>,
}

#[model(table_name = "pg_arrays")]
struct PgArrayNames {
    pub id: Id<PgArrayNames>,
    pub names: Option<Vec<String>>,
}

/// `PgArray.new[name]`: what a new record holds before anything is set.
fn new_value<M: Model>(record: &loco_orm::write::Unsaved<M>, name: &str) -> serde_json::Value {
    let attributes = record.attributes();
    let found = attributes.iter().find(|(n, _)| *n == name);
    found.map_or(serde_json::Value::Null, |(_, b)| {
        loco_orm_conformance::ser::bind(b)
    })
}

#[tokio::test]
async fn adapters__postgresql__array__test_default() {
    if rails_skipped() {
        return;
    }
    if known_gap(OracleDialect::Postgres, "unsaved-default-types") {
        return;
    }
    let mut m = with_rails_table().await;
    m.apply(|s| {
        s.add_column("pg_arrays", "score", |c| {
            c.array(|e| {
                e.integer();
            })
            .null()
            .default(vec![4, 4, 2]);
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_column: {e}"));
    let c = column(&m, "score").await;
    let ints = array_default(&c).map(|v| {
        v.iter()
            .map(|s| s.parse::<i64>().unwrap())
            .collect::<Vec<_>>()
    });
    check("L87", &ints);
    let record = PgArrayScore::new().unsaved(m.db()).await.unwrap();
    check("L88", &new_value(&record, "score"));
}

#[tokio::test]
async fn adapters__postgresql__array__test_default_strings() {
    if rails_skipped() {
        return;
    }
    if known_gap(OracleDialect::Postgres, "unsaved-default-types") {
        return;
    }
    let mut m = with_rails_table().await;
    m.apply(|s| {
        s.add_column("pg_arrays", "names", |c| {
            c.array(|e| {
                e.string();
            })
            .null()
            .default(vec!["foo".to_owned(), "bar".to_owned()]);
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_column: {e}"));
    let c = column(&m, "names").await;
    check("L97", &array_default(&c));
    let record = PgArrayNames::new().unsaved(m.db()).await.unwrap();
    check("L98", &new_value(&record, "names"));
}
