//! `migration/column_attributes_test.rb`.
//!
//! The helper's setup creates `test_models` (`Mig::test_models`). `TestModel` is a
//! `#[model]` with the columns of each test; `TestModel.columns_hash` is `db.schema()`.
use chrono::{Days, Months};
use loco_orm::raw;
use loco_orm::reflect::{DbColumn, Reflect};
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
    .first()
    .on(m.db())
    .await
    .unwrap_or_else(|e| panic!("format_type: {e}"))
    .map(|r| r.0)
}

/// `connection.columns(table).find { |c| c.name == name }`, as `db.schema()` reads it.
///
/// # Panics
/// When the table has no such column.
pub async fn db_column(m: &Mig, table: &str, name: &str) -> DbColumn {
    m.db()
        .schema()
        .column(table, name)
        .await
        .unwrap_or_else(|e| panic!("column: {e}"))
        .unwrap_or_else(|| panic!("{table} has no column {name}"))
}

/// `TestModel` with the column of this test.
#[model(table_name = "test_models")]
struct WithCommand {
    id: Id<WithCommand>,
    command: Option<String>,
}

#[tokio::test]
async fn migration__column_attributes__test_add_column_newline_default() {
    let mut m = Mig::new().await;
    m.test_models().await;
    m.apply(|s| {
        s.add_column("test_models", "command", |c| {
            c.string().null().default("foo\nbar");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_column: {e}"));
    // `TestModel.new.command`: a record that sets nothing gets the column default, which loco-orm
    // reads from the stored row.
    let row = WithCommand::new()
        .create()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("TestModel: {e}"));
    check("L17", &row.command);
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
    check(
        "L45",
        &db_column(&m, "test_models", "description").await.limit,
    );
}

#[tokio::test]
async fn migration__column_attributes__test_unabstracted_database_dependent_types() {
    // MySQL and PostgreSQL only.
    if rails_skipped() {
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

/// `TestModel` with the column of this test.
#[model(table_name = "test_models")]
pub struct WithWealth {
    pub id: Id<WithWealth>,
    #[column(decimal(30, 10))]
    pub wealth: Option<Decimal>,
}

/// `TestModel.first`.
async fn first_wealth(m: &Mig) -> Option<Decimal> {
    WithWealth::query()
        .order(WithWealth::id.asc())
        .first()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("TestModel.first: {e}"))
        .unwrap_or_else(|| panic!("TestModel.first: no row"))
        .wealth
}

#[tokio::test]
async fn migration__column_attributes__test_native_decimal_insert_manual_vs_automatic() {
    // Not SQLite: its decimal is a float.
    if rails_skipped() {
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
    m.execute("insert into test_models (wealth) values (12345678901234567890.0123456789)")
        .await
        .unwrap_or_else(|e| panic!("insert: {e}"));
    let wealth = first_wealth(&m).await;
    check("L69", &class_of(&wealth));
    check("L72", &wealth);

    WithWealth::query()
        .all_rows()
        .delete_all()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("TestModel.delete_all: {e}"));
    let correct: Decimal = "12345678901234567890.0123456789"
        .parse()
        .unwrap_or_else(|e| panic!("decimal: {e}"));
    WithWealth::new()
        .set(WithWealth::wealth, Some(correct))
        .create()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("TestModel.create: {e}"));
    let wealth = first_wealth(&m).await;
    check("L82", &class_of(&wealth));
    check("L85", &wealth);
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
    let wealth = db_column(&m, "test_models", "wealth").await;
    check("L93", &wealth.precision);
    check("L94", &wealth.scale);
}

#[tokio::test]
async fn migration__column_attributes__test_change_column_with_new_precision_and_scale() {
    // SQLite only: its decimal precision is kept in the schema, not enforced.
    if rails_skipped() {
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
            c.decimal(12, 8);
        });
    })
    .await
    .unwrap_or_else(|e| panic!("change_column: {e}"));
    let wealth = db_column(&m, "test_models", "wealth").await;
    check("L108", &wealth.precision);
    check("L109", &wealth.scale);
}

#[tokio::test]
async fn migration__column_attributes__test_change_column_preserve_other_column_precision_and_scale(
) {
    if rails_skipped() {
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
    let wealth = db_column(&m, "test_models", "wealth").await;
    check("L117", &wealth.precision);
    check("L118", &wealth.scale);

    m.apply(|s| {
        s.change_column("test_models", "last_name", |c| {
            c.string().not_null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("change_column: {e}"));
    let wealth = db_column(&m, "test_models", "wealth").await;
    check("L124", &wealth.precision);
    check("L125", &wealth.scale);
}

/// `TestModel` with the columns of this test.
#[model(table_name = "test_models")]
pub struct Bob {
    pub id: Id<Bob>,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub bio: Option<String>,
    pub age: Option<i32>,
    pub height: Option<f64>,
    #[column(decimal(30, 10))]
    pub wealth: Option<Decimal>,
    pub birthday: Option<NaiveDateTime>,
    pub favorite_day: Option<Date>,
    pub moment_of_truth: Option<NaiveDateTime>,
    pub male: Option<bool>,
}

#[tokio::test]
async fn migration__column_attributes__test_native_types() {
    // Not SQLite.
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    m.test_models().await;
    m.apply(|s| {
        for name in ["first_name", "last_name"] {
            s.add_column("test_models", name, |c| {
                c.string().null();
            });
        }
        s.add_column("test_models", "bio", |c| {
            c.text().null();
        });
        s.add_column("test_models", "age", |c| {
            c.integer().null();
        });
        s.add_column("test_models", "height", |c| {
            c.float().null();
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
    let now = m.db().now().naive_utc();
    // `18.years.ago` and `10.days.ago`.
    let birthday = now - Months::new(18 * 12);
    let favorite_day = (now - Days::new(10)).date();
    Bob::new()
        .set(Bob::first_name, "bob")
        .set(Bob::last_name, "bobsen")
        .set(Bob::bio, "I was born ....")
        .set(Bob::age, 18)
        .set(Bob::height, 1.78)
        .set(
            Bob::wealth,
            "12345678901234567890.0123456789"
                .parse::<Decimal>()
                .unwrap_or_else(|e| panic!("decimal: {e}")),
        )
        .set(Bob::birthday, birthday)
        .set(Bob::favorite_day, favorite_day)
        .set(
            Bob::moment_of_truth,
            "1782-10-10T21:40:18"
                .parse::<NaiveDateTime>()
                .unwrap_or_else(|e| panic!("time: {e}")),
        )
        .set(Bob::male, true)
        .create()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("TestModel.create: {e}"));
    let bob = Bob::query()
        .order(Bob::id.asc())
        .first()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("TestModel.first: {e}"))
        .unwrap_or_else(|| panic!("TestModel.first: no row"));
    check("L149", &bob.first_name);
    check("L150", &bob.last_name);
    check("L151", &bob.bio);
    check("L152", &bob.age);
    check("L157", &bob.wealth);
    check("L159", &(bob.male == Some(true)));
    check("L161", &class_of(&bob.first_name));
    check("L162", &class_of(&bob.last_name));
    check("L163", &class_of(&bob.bio));
    check("L164", &class_of(&bob.age));
    check("L165", &class_of(&bob.birthday));
    check("L166", &class_of(&bob.favorite_day));
    check("L167", &class_of(&bob.male));
    check("L168", &class_of(&bob.wealth));
}

#[tokio::test]
async fn migration__column_attributes__test_out_of_range_limit_should_raise() {
    // MySQL and PostgreSQL only.
    if rails_skipped() {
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
