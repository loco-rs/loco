//! `active_record_schema_test.rb`.
//!
//! `ActiveRecord::Schema.define { .. }` is a migration run in one go: the ports use
//! `Mig::apply`. `column_exists?(table, name, precision: 6, null: false)` is read off
//! the raw catalog: `null` from `Column::null`, `precision` from the declared type
//! (`timestamp(6) ..`, or PostgreSQL's default of 6 when the type names none).
//! loco-orm columns are NOT NULL unless `.null()`, and `create_table` adds no `id`.
use crate::migration__column_attributes::declared_type;
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::{known_gap, unchecked, Dialect as OracleDialect};
use loco_orm_conformance::prelude::*;

/// `column.precision` of a datetime column: the `(n)` of its declared type; a
/// PostgreSQL timestamp that names none has the default precision, 6.
fn precision_of(sql_type: &str) -> Option<i64> {
    let is_timestamp = sql_type.starts_with("timestamp") || sql_type.starts_with("datetime");
    match sql_type
        .split_once('(')
        .and_then(|(_, r)| r.split_once(')'))
    {
        Some((n, _)) => n.trim().parse().ok(),
        None => is_timestamp.then_some(6),
    }
}

/// `column_exists?(table, name, precision: 6, null: false)`.
async fn precision_6_not_null(m: &mut Mig, table: &str, name: &str) -> bool {
    let Some(ty) = declared_type(m, table, name).await else {
        return false;
    };
    let null = m
        .catalog()
        .column(table, name)
        .await
        .is_some_and(|c| c.null);
    precision_of(&ty) == Some(6) && !null
}

/// `column_exists?(table, name, :datetime)`: a timestamp without a time zone.
async fn without_zone(m: &mut Mig, name: &str) -> bool {
    declared_type(m, "has_timestamps", name)
        .await
        .is_some_and(|t| t.starts_with("timestamp") && t.ends_with("without time zone"))
}

#[tokio::test]
async fn active_record_schema__test_schema_load_with_multiple_indexes_for_column_of_different_names(
) {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("multiple_indexes", |t| {
            t.id();
            t.string("foo").null();
            t.index("foo").name("multiple_indexes_foo_1");
            t.index("foo").name("multiple_indexes_foo_2");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let mut names: Vec<String> = m
        .catalog()
        .indexes("multiple_indexes")
        .await
        .into_iter()
        .map(|i| i.name)
        .collect();
    names.sort();
    check("L120", &names.len());
    check("L121", &names);
}

#[tokio::test]
async fn active_record_schema__test_timestamps_with_and_without_zones() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("has_timestamps", |t| {
            t.id();
            t.datetime("default_format").null();
            t.datetime("without_time_zone").null();
            t.timestamp_naive("also_without_time_zone").null();
            t.timestamp("with_time_zone").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    check("L149", &without_zone(&mut m, "default_format").await);
    check("L150", &without_zone(&mut m, "without_time_zone").await);
    check(
        "L151",
        &without_zone(&mut m, "also_without_time_zone").await,
    );
    let with_zone = declared_type(&mut m, "has_timestamps", "with_time_zone")
        .await
        .is_some_and(|t| t.ends_with("with time zone") && !t.ends_with("without time zone"));
    check("L152", &with_zone);
}

/// The two `timestamps` columns, `precision: 6, null: false`, as the PostgreSQL
/// catalog reports them. SQLite declares loco-orm's timestamps as `TEXT`, where
/// Rails reports `datetime(6)` (GAPS-PP `sqlite-datetime-declared-type`).
async fn timestamps_are_precision_6(m: &mut Mig, keys: [&str; 2]) {
    check(
        keys[0],
        &precision_6_not_null(m, "has_timestamps", "created_at").await,
    );
    check(
        keys[1],
        &precision_6_not_null(m, "has_timestamps", "updated_at").await,
    );
}

#[tokio::test]
async fn active_record_schema__test_timestamps_with_implicit_default_on_create_table() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("has_timestamps", |t| {
            t.id();
            t.timestamps();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    timestamps_are_precision_6(&mut m, ["L163", "L164"]).await;
}

#[tokio::test]
async fn active_record_schema__test_timestamps_with_implicit_default_on_change_table() {
    // `t.timestamps default: Time.now`
    for dialect in OracleDialect::ALL {
        if known_gap(dialect, "change-table-timestamps-default") {
            return;
        }
    }
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("has_timestamps", |t| {
            t.id();
        });
        s.change_table("has_timestamps", |t| {
            t.timestamps();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("change_table: {e}"));
    timestamps_are_precision_6(&mut m, ["L176", "L177"]).await;
}

#[tokio::test]
async fn active_record_schema__test_timestamps_with_implicit_default_on_change_table_with_bulk() {
    if rails_skipped() {
        return;
    }
    // `t.timestamps default: Time.now`
    for dialect in OracleDialect::ALL {
        if known_gap(dialect, "change-table-timestamps-default") {
            return;
        }
    }
    let mut m = Mig::new().await;
    // `bulk: true` joins the `ALTER`s into one statement; the catalog result is the same.
    m.apply(|s| {
        s.create_table("has_timestamps", |t| {
            t.id();
        });
        s.change_table_bulk("has_timestamps", |t| {
            t.timestamps();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("change_table: {e}"));
    timestamps_are_precision_6(&mut m, ["L190", "L191"]).await;
}

#[tokio::test]
async fn active_record_schema__test_timestamps_with_implicit_default_on_add_timestamps() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("has_timestamps", |t| {
            t.id();
        });
        s.add_timestamps_with("has_timestamps", |c| {
            c.default(chrono::Utc::now());
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_column: {e}"));
    timestamps_are_precision_6(&mut m, ["L201", "L202"]).await;
}

#[tokio::test]
async fn active_record_schema__test_has_primary_key() {
    use loco_orm::migrate::PrimaryKeyPrefix;
    use loco_orm::raw;
    use loco_orm::reflect::Reflect;
    let mut m = Mig::new().await;
    // `primary_key_prefix_type = :table_name_with_underscore`, then a migration run, which
    // makes the ledger: its key is `version` whatever the prefix names `t.id()` keys.
    m.apply(|s| s.primary_key_prefix(PrimaryKeyPrefix::TableNameWithUnderscore))
        .await
        .unwrap_or_else(|e| panic!("migrate: {e}"));
    let key = m
        .db()
        .schema()
        .primary_key("schema_migrations")
        .await
        .unwrap_or_else(|e| panic!("primary_key: {e}"));
    check("L29", &key.first());
    // `assert_difference "@schema_migration.count", 1 { create_version(12) }`.
    let count = |m: &Mig| {
        let db = m.db().clone();
        async move {
            raw::query::<(i64,)>("SELECT count(*) FROM schema_migrations")
                .one()
                .on(&db)
                .await
                .unwrap_or_else(|e| panic!("count: {e}"))
                .0
        }
    };
    let before = count(&m).await;
    let now = if m.dialect() == loco_orm_conformance::oracle::Dialect::Sqlite {
        "CURRENT_TIMESTAMP"
    } else {
        "now()"
    };
    m.execute(&format!(
        "INSERT INTO schema_migrations (version, name, applied_at) VALUES (12, 'x', {now})"
    ))
    .await
    .unwrap_or_else(|e| panic!("create_version: {e}"));
    let after = count(&m).await;
    check("L31", &(after - before));
}

// ---- `Schema.define(version: n) { .. }` (queue 205, D2518) -----------------------------------
//
// Rails' `ActiveRecord::Schema.define(version: 7)` runs its block as one migration and records version 7 in
// `schema_migrations`. loco-orm's equivalent is a `Migrator` holding one migration numbered 7 (the schema
// file `DatabaseTasks` loads is the same thing, D129). `select_all` is written as Rails' result shape.

use loco_orm::migrate::{Migrations, Migrator, TableNames};
use loco_orm::reflect::Reflect;

async fn define(
    m: &Mig,
    version: i64,
    f: impl Fn(&mut loco_orm::migrate::Schema) + Send + Sync + 'static,
) {
    Migrator::new(
        m.db(),
        Migrations::new().add(version, "schema", loco_orm_conformance::mig::Step::new(f)),
    )
    .up()
    .await
    .unwrap_or_else(|e| panic!("define: {e}"));
}

/// `connection.select_all("SELECT * FROM <table>")`, in the shape the oracle records. A `schema_migrations` version
/// is text in Rails (`"7"`); the raw reader may read it as an integer, so every cell is written as its text.
async fn select_all(m: &Mig, table: &str) -> serde_json::Value {
    use loco_orm::raw::Cast;
    // loco-orm's `schema_migrations` keeps more than Rails' single `version` column (name, run time): read the version.
    let list = if table == "schema_migrations" {
        "version"
    } else {
        "*"
    };
    let rs = loco_orm::raw::select_all(&format!("SELECT {list} FROM {table}"))
        .run()
        .on(m.db())
        .await
        .unwrap();
    let rows: Vec<Vec<serde_json::Value>> = rs
        .rows()
        .iter()
        .map(|r| {
            r.iter()
                .map(|c| match c {
                    Cast::Null => serde_json::Value::Null,
                    Cast::Int(i) => serde_json::json!(i.to_string()),
                    Cast::Float(f) => serde_json::json!(f.to_string()),
                    Cast::Text(s) => serde_json::json!(s),
                })
                .collect()
        })
        .collect();
    serde_json::json!({ "__result": { "columns": rs.columns(), "rows": rows } })
}

#[tokio::test]
async fn active_record_schema__test_schema_define() {
    let m = Mig::new().await;
    define(&m, 7, |s| {
        s.create_table("fruits", |t| {
            t.id();
            t.string("color").null();
            t.string("fruit_size").null();
            t.string("texture").null();
            t.string("flavor").null();
        });
    })
    .await;
    check("L61", &select_all(&m, "fruits").await);
    check("L62", &select_all(&m, "schema_migrations").await);
    let migrator = Migrator::new(m.db(), Migrations::new());
    check(
        "L63",
        &loco_orm_conformance::mig::current_version(&migrator)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn active_record_schema__test_schema_subclass() {
    let m = Mig::new().await;
    define(&m, 9, |s| {
        s.create_table("fruits", |t| {
            t.id();
        });
    })
    .await;
    check("L99", &select_all(&m, "fruits").await);
}

// A row that was `na(R04)` (unit XN, D3302): the version text is read as a number first.
#[tokio::test]
async fn active_record_schema__test_normalize_version() {
    use loco_orm::migrate::normalize_migration_number as normalize;
    let _cx = Cx::new(&[]).await;
    check("L103", &normalize("0000118"));
    check("L104", &normalize("2"));
    check("L105", &normalize("0017"));
    check("L106", &normalize("20131219224947"));
}

#[tokio::test]
async fn active_record_schema__test_schema_without_version_is_the_current_version_schema() {
    let _m = Mig::new().await;
    use loco_orm::migrate::{Compat, Schema};
    let schema = Schema::new();
    // `schema_class < Migration[current_version]`, `not < Migration[7.0]`.
    let current = Compat::find(&format!("{:.1}", Compat::Current.version()))
        .map(|c| c == schema.compat_level());
    check("L40", &current.unwrap_or(false));
    check(
        "L41",
        &(schema.compat_level() <= Compat::V7_0).then_some(true),
    );
    unchecked(
        "L42",
        &["assert"],
        "Schema::Definition: a schema has no ancestors",
    );
}

#[tokio::test]
async fn active_record_schema__test_schema_version_accessor() {
    let _m = Mig::new().await;
    use loco_orm::migrate::{Compat, Schema};
    // `ActiveRecord::Schema[6.1]`
    let mut schema = Schema::new();
    schema.compat(Compat::find("6.1").unwrap_or_default());
    check("L47", &(schema.compat_level() == Compat::V6_1));
    unchecked(
        "L48",
        &["assert"],
        "Schema::Definition: a schema has no ancestors",
    );
}

#[tokio::test]
async fn active_record_schema__test_schema_define_with_table_name_prefix() {
    let m = Mig::new().await;
    // `ActiveRecord::Base.table_name_prefix = "nep_"`
    let names = TableNames::new("nep_", "");
    let fruits = loco_orm_conformance::mig::Step::new(|s| {
        s.create_table("fruits", |t| {
            t.id();
            t.string("color").null();
            t.string("fruit_size").null();
            t.string("texture").null();
            t.string("flavor").null();
        });
    });
    Migrator::new(m.db(), Migrations::new().add(7, "schema", fruits))
        .table_names(&names)
        .up()
        .await
        .unwrap_or_else(|e| panic!("define: {e}"));
    let migrator = Migrator::new(m.db(), Migrations::new()).table_names(&names);
    let version = loco_orm_conformance::mig::current_version(&migrator).await;
    // `drop_table :nep_fruits`, `drop_table :nep_schema_migrations`: both are there under the prefix.
    let tables = m.db().schema().tables().await.unwrap();
    let there = ["nep_fruits", "nep_schema_migrations"]
        .iter()
        .all(|name| tables.iter().any(|t| t == name));
    check("L77", &there.then_some(version.unwrap()));
}
