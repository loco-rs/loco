//! `active_record_schema_test.rb`.
//!
//! `ActiveRecord::Schema.define { .. }` is a migration run in one go: the ports use
//! `Mig::apply`. `column_exists?(table, name, precision: 6, null: false)` is read off
//! the raw catalog: `null` from `Column::null`, `precision` from the declared type
//! (`timestamp(6) ..`, or PostgreSQL's default of 6 when the type names none).
//! loco-orm columns are NOT NULL unless `.null()`, and `create_table` adds no `id`.
use crate::migration__column_attributes::declared_type;
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::Dialect;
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
            t.datetime("also_without_time_zone").null();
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
    if known_gap(Dialect::Sqlite, "sqlite-datetime-declared-type") {
        return;
    }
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
    if known_gap(Dialect::Sqlite, "sqlite-datetime-declared-type") {
        return;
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
    if known_gap(Dialect::Sqlite, "sqlite-datetime-declared-type") {
        return;
    }
    let mut m = Mig::new().await;
    // `bulk: true` joins the `ALTER`s into one statement; the catalog result is the same.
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
    timestamps_are_precision_6(&mut m, ["L190", "L191"]).await;
}

#[tokio::test]
async fn active_record_schema__test_timestamps_with_implicit_default_on_add_timestamps() {
    if known_gap(Dialect::Sqlite, "sqlite-datetime-declared-type") {
        return;
    }
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("has_timestamps", |t| {
            t.id();
        });
        s.add_column("has_timestamps", "created_at", |c| {
            c.timestamp();
        });
        s.add_column("has_timestamps", "updated_at", |c| {
            c.timestamp();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_column: {e}"));
    timestamps_are_precision_6(&mut m, ["L201", "L202"]).await;
}
