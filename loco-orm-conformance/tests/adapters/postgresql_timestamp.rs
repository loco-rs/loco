//! `adapters/postgresql/timestamp_test.rb`, the `add_column :datetime` rows
//! (`PostgresqlTimestampMigrationTest`, `change-table`).
use loco_orm::migrate::{set_datetime_type, DatetimeType};
use loco_orm::raw::{self, Cast};
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;
use serde_json::{json, Map, Value};

/// `PostgresqlTimestampWithZone` is `postgresql_timestamp_with_zones` (`id`, `time`).
async fn with_table() -> Mig {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("postgresql_timestamp_with_zones", |t| {
            t.id();
            t.timestamp("time").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    m
}

/// `with_postgresql_datetime_type(type) { .. }`: what `datetime` is while it runs, put
/// back afterwards.
pub(crate) struct DatetimeAs;

impl DatetimeAs {
    pub(crate) fn new(ty: DatetimeType) -> Self {
        set_datetime_type(ty);
        Self
    }
}

impl Drop for DatetimeAs {
    fn drop(&mut self) {
        set_datetime_type(DatetimeType::Timestamp);
    }
}

/// `execute("select <columns> from information_schema.columns where column_name = 'times'")
/// .to_a.first`, in the scratch schema.
async fn first_row(m: &Mig, columns: &[&str]) -> Value {
    let sql = format!(
        "select {} from information_schema.columns where column_name = 'times' \
         and table_schema = current_schema()",
        columns.join(", ")
    );
    let rs = raw::select_all(&sql)
        .run()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("query: {e}"));
    let row = rs.rows().first().expect("no `times` column");
    let mut out = Map::new();
    for (name, cell) in columns.iter().zip(row) {
        match cell {
            Cast::Text(s) => out.insert((*name).to_owned(), json!(s)),
            other => panic!("not text: {other:?}"),
        };
    }
    Value::Object(out)
}

#[tokio::test]
async fn adapters__postgresql__timestamp__test_adds_column_as_timestamp() {
    if rails_skipped() {
        return;
    }
    let mut m = with_table().await;
    m.apply(|s| {
        s.add_column("postgresql_timestamp_with_zones", "times", |c| {
            c.datetime().null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_column: {e}"));
    check("L174", &first_row(&m, &["data_type"]).await);
}

#[tokio::test]
async fn adapters__postgresql__timestamp__test_adds_column_as_timestamptz_if_datetime_type_changed()
{
    if rails_skipped() {
        return;
    }
    let mut m = with_table().await;
    let _as = DatetimeAs::new(DatetimeType::Timestamptz);
    m.apply(|s| {
        s.add_column("postgresql_timestamp_with_zones", "times", |c| {
            c.datetime().null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_column: {e}"));
    check("L186", &first_row(&m, &["data_type"]).await);
}

#[tokio::test]
async fn adapters__postgresql__timestamp__test_adds_column_as_custom_type() {
    if rails_skipped() {
        return;
    }
    let mut m = with_table().await;
    m.execute("CREATE TYPE custom_time_format AS ENUM ('past', 'present', 'future')")
        .await
        .unwrap_or_else(|e| panic!("create type: {e}"));
    let _as = DatetimeAs::new(DatetimeType::Named("custom_time_format"));
    m.apply(|s| {
        s.add_column("postgresql_timestamp_with_zones", "times", |c| {
            c.datetime().null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_column: {e}"));
    check("L202", &first_row(&m, &["data_type", "udt_name"]).await);
}
