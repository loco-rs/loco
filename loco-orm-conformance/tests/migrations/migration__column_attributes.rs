//! `migration/column_attributes_test.rb`.
//!
//! The helper's setup creates `test_models` (`Mig::test_models`). Rails reads
//! `TestModel.columns_hash` / rows; the ports read the raw catalog and rows
//! (`catalog.rs`, `raw`).
use loco_orm::raw;
use loco_orm::{Date, Decimal, NaiveDateTime};
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::Dialect;
use loco_orm_conformance::prelude::*;
use serde_json::{json, Value};

/// The Ruby class of a value as the oracle serialised it, read off its JSON form.
fn class_of<T: Ser + ?Sized>(v: &T) -> Value {
    let name = match v.ser() {
        Value::Object(o) if o.contains_key("__decimal") => "BigDecimal",
        Value::Bool(true) => "TrueClass",
        Value::Number(_) => "Integer",
        Value::String(s) if s.len() == 10 && s.as_bytes()[4] == b'-' => "Date",
        Value::String(s) if s.ends_with('Z') && s.contains('T') => "Time",
        _ => "String",
    };
    json!({ "__class": name })
}

/// The columns `test_native_types` reads back.
type Bob = (
    String,
    String,
    String,
    i32,
    Decimal,
    bool,
    NaiveDateTime,
    Date,
);

/// The declared type of a column as the adapter spells it: `varchar(255)`,
/// `numeric(9,7)`, `timestamp(6) without time zone`, `text[]` (PostgreSQL's
/// `format_type`, which keeps the modifiers `information_schema.data_type` drops).
pub async fn declared_type(m: &mut Mig, table: &str, column: &str) -> Option<String> {
    if m.dialect() == Dialect::Sqlite {
        return m.catalog().column(table, column).await.map(|c| c.sql_type);
    }
    raw::query::<(String,)>(&format!(
        "SELECT format_type(a.atttypid, a.atttypmod) FROM pg_attribute a \
         JOIN pg_class c ON c.oid = a.attrelid \
         WHERE c.relname = '{table}' AND c.relnamespace = current_schema()::regnamespace \
         AND a.attname = '{column}' AND NOT a.attisdropped"
    ))
    .first(m.db())
    .await
    .unwrap_or_else(|e| panic!("format_type: {e}"))
    .map(|r| r.0)
}

/// The `(precision, scale)` of a declared type such as `decimal(9,7)`.
fn precision_scale(sql_type: &str) -> (Option<i64>, Option<i64>) {
    let inner = sql_type
        .split_once('(')
        .and_then(|(_, r)| r.split_once(')'))
        .map(|(i, _)| i);
    let mut parts = inner.into_iter().flat_map(|i| i.split(','));
    let mut next = || parts.next().and_then(|p| p.trim().parse().ok());
    (next(), next())
}

#[tokio::test]
async fn migration__column_attributes__test_add_column_newline_default() {
    let mut m = Mig::new().await;
    m.test_models().await;
    m.apply(|s| {
        s.add_column("test_models", "command", |c| {
            c.string().default("foo\nbar");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_column: {e}"));
    // `TestModel.new.command` is the column default.
    m.execute("insert into test_models (id) values (1)")
        .await
        .unwrap_or_else(|e| panic!("insert: {e}"));
    let row = raw::query::<(String,)>("SELECT command FROM test_models")
        .one(m.db())
        .await
        .unwrap_or_else(|e| panic!("select: {e}"));
    check("L17", &row.0);
}

#[tokio::test]
async fn migration__column_attributes__test_add_remove_single_field_using_string_arguments() {
    let mut m = Mig::new().await;
    m.test_models().await;
    check(
        "L21",
        &!m.catalog()
            .column_names("test_models")
            .await
            .contains(&"last_name".into()),
    );
    m.apply(|s| {
        s.add_column("test_models", "last_name", |c| {
            c.string().null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_column: {e}"));
    check(
        "L24",
        &m.catalog()
            .column_names("test_models")
            .await
            .contains(&"last_name".into()),
    );
    m.apply(|s| s.remove_column("test_models", "last_name"))
        .await
        .unwrap_or_else(|e| panic!("remove_column: {e}"));
    check(
        "L27",
        &!m.catalog()
            .column_names("test_models")
            .await
            .contains(&"last_name".into()),
    );
}

#[tokio::test]
async fn migration__column_attributes__test_add_remove_single_field_using_symbol_arguments() {
    let mut m = Mig::new().await;
    m.test_models().await;
    check(
        "L31",
        &!m.catalog()
            .column_names("test_models")
            .await
            .contains(&"last_name".into()),
    );
    m.apply(|s| {
        s.add_column("test_models", "last_name", |c| {
            c.string().null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_column: {e}"));
    check(
        "L34",
        &m.catalog()
            .column_names("test_models")
            .await
            .contains(&"last_name".into()),
    );
    m.apply(|s| s.remove_column("test_models", "last_name"))
        .await
        .unwrap_or_else(|e| panic!("remove_column: {e}"));
    check(
        "L37",
        &!m.catalog()
            .column_names("test_models")
            .await
            .contains(&"last_name".into()),
    );
}

#[tokio::test]
async fn migration__column_attributes__test_add_column_without_limit() {
    let mut m = Mig::new().await;
    m.test_models().await;
    // `limit: nil`: an unbounded string.
    m.apply(|s| {
        s.add_column("test_models", "description", |c| {
            c.string().null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_column: {e}"));
    let description = m.catalog().column("test_models", "description").await;
    check(
        "L45",
        &description.and_then(|c| precision_scale(&c.sql_type).0),
    );
}

#[tokio::test]
async fn migration__column_attributes__test_unabstracted_database_dependent_types() {
    // MySQL and PostgreSQL only.
    if Dialect::current() != Dialect::Postgres {
        return;
    }
    let mut m = Mig::new().await;
    m.test_models().await;
    m.apply(|s| {
        s.add_column("test_models", "intelligence_quotient", |c| {
            c.small_integer().null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_column: {e}"));
    let iq = m
        .catalog()
        .column("test_models", "intelligence_quotient")
        .await;
    check("L52", &iq.map(|c| c.sql_type));
}

#[tokio::test]
async fn migration__column_attributes__test_native_decimal_insert_manual_vs_automatic() {
    // Not SQLite: its decimal is a float.
    if Dialect::current() == Dialect::Sqlite {
        return;
    }
    let mut m = Mig::new().await;
    m.test_models().await;
    m.apply(|s| {
        s.add_column("test_models", "wealth", |c| {
            c.decimal(30, 10).null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_column: {e}"));
    m.execute("insert into test_models (id, wealth) values (1, 12345678901234567890.0123456789)")
        .await
        .unwrap_or_else(|e| panic!("insert: {e}"));
    let row = raw::query::<(Decimal,)>("SELECT wealth FROM test_models")
        .one(m.db())
        .await
        .unwrap_or_else(|e| panic!("select: {e}"));
    check("L69", &class_of(&row.0));
    check("L72", &row.0);

    m.execute("delete from test_models")
        .await
        .unwrap_or_else(|e| panic!("delete: {e}"));
    // `TestModel.create wealth: BigDecimal(..)`.
    let wealth: Decimal = "12345678901234567890.0123456789"
        .parse()
        .unwrap_or_else(|e| panic!("decimal: {e}"));
    raw::execute("insert into test_models (id, wealth) values (2, $1)")
        .bind(wealth)
        .run(m.db())
        .await
        .unwrap_or_else(|e| panic!("insert: {e}"));
    let row = raw::query::<(Decimal,)>("SELECT wealth FROM test_models")
        .one(m.db())
        .await
        .unwrap_or_else(|e| panic!("select: {e}"));
    check("L82", &class_of(&row.0));
    check("L85", &row.0);
}

#[tokio::test]
async fn migration__column_attributes__test_add_column_with_precision_and_scale() {
    let mut m = Mig::new().await;
    m.test_models().await;
    m.apply(|s| {
        s.add_column("test_models", "wealth", |c| {
            c.decimal(9, 7).null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_column: {e}"));
    let wealth = declared_type(&mut m, "test_models", "wealth").await;
    let (precision, scale) = wealth.map_or((None, None), |t| precision_scale(&t));
    check("L93", &precision);
    check("L94", &scale);
}

#[tokio::test]
async fn migration__column_attributes__test_change_column_with_new_precision_and_scale() {
    // SQLite only: its decimal precision is kept in the schema, not enforced.
    if Dialect::current() != Dialect::Sqlite {
        return;
    }
    let mut m = Mig::new().await;
    m.test_models().await;
    m.apply(|s| {
        s.add_column("test_models", "wealth", |c| {
            c.decimal(9, 7).null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_column: {e}"));
    m.apply(|s| {
        s.change_column("test_models", "wealth", |c| {
            c.decimal(12, 8).null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("change_column: {e}"));
    let wealth = m.catalog().column("test_models", "wealth").await;
    let (precision, scale) = wealth.map_or((None, None), |c| precision_scale(&c.sql_type));
    check("L108", &precision);
    check("L109", &scale);
}

#[tokio::test]
async fn migration__column_attributes__test_change_column_preserve_other_column_precision_and_scale(
) {
    if Dialect::current() != Dialect::Sqlite {
        return;
    }
    let mut m = Mig::new().await;
    m.test_models().await;
    m.apply(|s| {
        s.add_column("test_models", "last_name", |c| {
            c.string().null();
        });
        s.add_column("test_models", "wealth", |c| {
            c.decimal(9, 7).null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_column: {e}"));
    let wealth = m.catalog().column("test_models", "wealth").await;
    let (precision, scale) = wealth.map_or((None, None), |c| precision_scale(&c.sql_type));
    check("L117", &precision);
    check("L118", &scale);

    m.apply(|s| {
        s.change_column("test_models", "last_name", |c| {
            c.string();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("change_column: {e}"));
    let wealth = m.catalog().column("test_models", "wealth").await;
    let (precision, scale) = wealth.map_or((None, None), |c| precision_scale(&c.sql_type));
    check("L124", &precision);
    check("L125", &scale);
}

#[tokio::test]
async fn migration__column_attributes__test_native_types() {
    // Not SQLite.
    if Dialect::current() == Dialect::Sqlite {
        return;
    }
    let mut m = Mig::new().await;
    m.test_models().await;
    m.apply(|s| {
        s.add_column("test_models", "first_name", |c| {
            c.string().null();
        });
        s.add_column("test_models", "last_name", |c| {
            c.string().null();
        });
        s.add_column("test_models", "bio", |c| {
            c.text().null();
        });
        s.add_column("test_models", "age", |c| {
            c.integer().null();
        });
        s.add_column("test_models", "height", |c| {
            c.double().null();
        });
        s.add_column("test_models", "wealth", |c| {
            c.decimal(30, 10).null();
        });
        s.add_column("test_models", "birthday", |c| {
            c.datetime().null();
        });
        s.add_column("test_models", "favorite_day", |c| {
            c.date().null();
        });
        s.add_column("test_models", "moment_of_truth", |c| {
            c.datetime().null();
        });
        s.add_column("test_models", "male", |c| {
            c.boolean().null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_column: {e}"));
    m.execute(
        "insert into test_models (id, first_name, last_name, bio, age, height, wealth, \
         birthday, favorite_day, moment_of_truth, male) values (1, 'bob', 'bobsen', \
         'I was born ....', 18, 1.78, 12345678901234567890.0123456789, \
         '2008-12-03 10:00:00', '2026-11-23', '1782-10-10 21:40:18', true)",
    )
    .await
    .unwrap_or_else(|e| panic!("insert: {e}"));
    let bob = raw::query::<Bob>(
        "SELECT first_name, last_name, bio, age, wealth, male, birthday, favorite_day \
         FROM test_models",
    )
    .one(m.db())
    .await
    .unwrap_or_else(|e| panic!("select: {e}"));
    check("L149", &bob.0);
    check("L150", &bob.1);
    check("L151", &bob.2);
    check("L152", &bob.3);
    check("L157", &bob.4);
    check("L159", &bob.5);
    check("L161", &class_of(&bob.0));
    check("L162", &class_of(&bob.1));
    check("L163", &class_of(&bob.2));
    check("L164", &class_of(&bob.3));
    check("L165", &class_of(&bob.6));
    check("L166", &class_of(&bob.7));
    check("L167", &class_of(&bob.5));
    check("L168", &class_of(&bob.4));
}

#[tokio::test]
async fn migration__column_attributes__test_out_of_range_limit_should_raise() {
    // MySQL and PostgreSQL only.
    if Dialect::current() != Dialect::Postgres {
        return;
    }
    let mut m = Mig::new().await;
    m.test_models().await;
    // `limit:` applies to string and char columns only: any limit on an integer,
    // text or binary column is a configuration error (Rails: out-of-range ones).
    let r = m
        .apply(|s| {
            s.add_column("test_models", "integer_too_big", |c| {
                c.integer().limit(10);
            });
        })
        .await;
    check_err("L174", &r);
    let r = m
        .apply(|s| {
            s.add_column("test_models", "text_too_big", |c| {
                c.text().limit(u32::MAX);
            });
        })
        .await;
    check_err("L175", &r);
    let r = m
        .apply(|s| {
            s.add_column("test_models", "binary_too_big", |c| {
                c.binary().limit(u32::MAX);
            });
        })
        .await;
    check_err("L176", &r);
}
