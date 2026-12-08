//! Unit S2 (D120): reflection rows with no loco-orm counterpart, recorded as `known_gap`
//! (rows in `research/orm-eval/state/GAPS-PP.md`).
use loco_orm_conformance::oracle::Dialect;
use loco_orm::raw::{self, Cast, CastType, ResultSet};
use loco_orm_conformance::ar::assoc::hb::Class;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn column_alias__test_column_alias() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let records = raw::select_all("SELECT id AS pk FROM topics").run(&tx).await;
    check("L11", &records.map(|r| r.columns().to_vec()));
}

#[tokio::test]
#[allow(unused_variables)]
async fn result__test_cast_values_returns_rows_after_type_casting() {
    let cx = Cx::new(&[]).await;
    let col = |n: &str| n.to_owned();
    let values = || vec![vec![Cast::Text("1.1".into()), Cast::Text("2.2".into())], vec![Cast::Text("3.3".into()), Cast::Text("4.4".into())]];

    let result = ResultSet::new(vec![col("col1"), col("col2")], values(), vec![Some(CastType::Integer), Some(CastType::Float)]);
    check("L89", &result.cast_values());
}

#[tokio::test]
#[allow(unused_variables)]
async fn result__test_cast_values_uses_identity_type_for_unknown_types() {
    let cx = Cx::new(&[]).await;
    let col = |n: &str| n.to_owned();
    let values = || vec![vec![Cast::Text("1.1".into()), Cast::Text("2.2".into())], vec![Cast::Text("3.3".into()), Cast::Text("4.4".into())]];

    let result = ResultSet::new(vec![col("col1"), col("col2")], values(), vec![Some(CastType::Integer)]);
    check("L98", &result.cast_values());
}

#[tokio::test]
#[allow(unused_variables)]
async fn result__test_cast_values_returns_single_dimensional_array_if_single_column() {
    let cx = Cx::new(&[]).await;
    let rows = vec![vec![Cast::Text("1.1".into())], vec![Cast::Text("3.3".into())]];
    let result = ResultSet::new(vec!["col1".to_owned()], rows, vec![Some(CastType::Integer)]);
    check("L107", &result.cast_column());
}

#[tokio::test]
#[allow(unused_variables)]
async fn result__test_cast_values_can_receive_types_to_use_instead() {
    let cx = Cx::new(&[]).await;
    let col = |n: &str| n.to_owned();
    let values = || vec![vec![Cast::Text("1.1".into()), Cast::Text("2.2".into())], vec![Cast::Text("3.3".into()), Cast::Text("4.4".into())]];

    let result = ResultSet::new(vec![col("col1"), col("col2")], values(), vec![Some(CastType::Integer), Some(CastType::Float)]);
    check("L116", &result.cast_values_with(&[("col1", CastType::Float)]));
}

#[tokio::test]
#[allow(unused_variables)]
async fn result__test_column_types_handles_nil_types_in_the_column_types_array() {
    let cx = Cx::new(&[]).await;
    let col = |n: &str| n.to_owned();
    let values = || vec![vec![Cast::Text("1.1".into()), Cast::Text("2.2".into())], vec![Cast::Text("3.3".into()), Cast::Text("4.4".into())]];

    let result = ResultSet::new(vec![col("col1"), col("col2")], values(), vec![Some(CastType::Integer), None]);
    check("L159", &result.column_type("col1").is_some());
    check("L160", &result.column_type("col2").is_some());
    let identity = result.column_type("col2").unwrap_or_else(|| panic!("col2 has a type"));
    check("L162", &Class(match identity { CastType::Identity => "ActiveModel::Type::Value", _ => "other" }));
    check("L164", &identity.cast(&Cast::Text("test value".into())));
}

#[tokio::test]
async fn scoping__named_scoping__test_scoped_are_lazy_loaded_if_table_still_does_not_exist() {
    if rails_skipped() {
        return;
    }
    if known_gap(Dialect::Sqlite, "lazy-schema-load") {
        return;
    }
    if known_gap(Dialect::Postgres, "lazy-schema-load") {
        return;
    }
}
