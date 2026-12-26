//! Unit S2 (D120): reflection rows with no loco-orm counterpart, recorded as `known_gap`
//! (rows in `research/orm-eval/state/GAPS-PP.md`).
use loco_orm::raw::{self, Cast, CastType, ResultSet};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn column_alias__test_column_alias() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let records = raw::select_all("SELECT id AS pk FROM topics")
        .run()
        .on(&tx)
        .await;
    check("L11", &records.map(|r| r.columns().to_vec()));
}

#[tokio::test]
#[allow(unused_variables)]
async fn result__test_cast_values_returns_rows_after_type_casting() {
    let cx = Cx::new(&[]).await;
    let col = |n: &str| n.to_owned();
    let values = || {
        vec![
            vec![Cast::Text("1.1".into()), Cast::Text("2.2".into())],
            vec![Cast::Text("3.3".into()), Cast::Text("4.4".into())],
        ]
    };

    let result = ResultSet::new(
        vec![col("col1"), col("col2")],
        values(),
        vec![Some(CastType::Integer), Some(CastType::Float)],
    );
    check("L89", &result.cast_values());
}

#[tokio::test]
#[allow(unused_variables)]
async fn result__test_cast_values_uses_identity_type_for_unknown_types() {
    let cx = Cx::new(&[]).await;
    let col = |n: &str| n.to_owned();
    let values = || {
        vec![
            vec![Cast::Text("1.1".into()), Cast::Text("2.2".into())],
            vec![Cast::Text("3.3".into()), Cast::Text("4.4".into())],
        ]
    };

    let result = ResultSet::new(
        vec![col("col1"), col("col2")],
        values(),
        vec![Some(CastType::Integer)],
    );
    check("L98", &result.cast_values());
}

#[tokio::test]
#[allow(unused_variables)]
async fn result__test_cast_values_returns_single_dimensional_array_if_single_column() {
    let cx = Cx::new(&[]).await;
    let rows = vec![
        vec![Cast::Text("1.1".into())],
        vec![Cast::Text("3.3".into())],
    ];
    let result = ResultSet::new(vec!["col1".to_owned()], rows, vec![Some(CastType::Integer)]);
    check("L107", &result.cast_column());
}

#[tokio::test]
#[allow(unused_variables)]
async fn result__test_cast_values_can_receive_types_to_use_instead() {
    let cx = Cx::new(&[]).await;
    let col = |n: &str| n.to_owned();
    let values = || {
        vec![
            vec![Cast::Text("1.1".into()), Cast::Text("2.2".into())],
            vec![Cast::Text("3.3".into()), Cast::Text("4.4".into())],
        ]
    };

    let result = ResultSet::new(
        vec![col("col1"), col("col2")],
        values(),
        vec![Some(CastType::Integer), Some(CastType::Float)],
    );
    check(
        "L116",
        &result.cast_values_with(&[("col1", CastType::Float)]),
    );
}

#[tokio::test]
#[allow(unused_variables)]
async fn result__test_column_types_handles_nil_types_in_the_column_types_array() {
    let cx = Cx::new(&[]).await;
    let col = |n: &str| n.to_owned();
    let values = || {
        vec![
            vec![Cast::Text("1.1".into()), Cast::Text("2.2".into())],
            vec![Cast::Text("3.3".into()), Cast::Text("4.4".into())],
        ]
    };

    let result = ResultSet::new(
        vec![col("col1"), col("col2")],
        values(),
        vec![Some(CastType::Integer), None],
    );
    // `assert_not_nil`: the type object itself.
    let recorded = |name: &str| {
        result
            .column_type(name)
            .map(|t| serde_json::json!({ "__type": t.ser()["__class"] }))
    };
    check("L159", &recorded("col1"));
    check("L160", &recorded("col2"));
    let identity = result
        .column_type("col2")
        .unwrap_or_else(|| panic!("col2 has a type"));
    check("L162", &identity);
    check("L164", &identity.cast(&Cast::Text("test value".into())));
}

fn rows_3() -> ResultSet {
    let text = |s: &str| Cast::Text(s.into());
    ResultSet::new(
        vec!["col_1".to_owned(), "col_2".to_owned()],
        (1..=3)
            .map(|n| {
                vec![
                    text(&format!("row {n} col 1")),
                    text(&format!("row {n} col 2")),
                ]
            })
            .collect(),
        Vec::new(),
    )
    .with_affected_rows(3)
}

fn as_object<V: loco_orm_conformance::ser::Ser>(pairs: Vec<(String, V)>) -> serde_json::Value {
    serde_json::Value::Object(pairs.into_iter().map(|(k, v)| (k, v.ser())).collect())
}

#[tokio::test]
async fn result__test_includes_column() {
    let _cx = Cx::new(&[]).await;
    let result = rows_3();
    check("L16", &result.includes_column("col_1"));
    check("L17", &result.includes_column("foo"));
}

#[tokio::test]
async fn result__test_length() {
    let _cx = Cx::new(&[]).await;
    check("L21", &rows_3().len());
}

#[tokio::test]
async fn result__test_to_a_returns_row_hashes() {
    let _cx = Cx::new(&[]).await;
    check("L25", &rows_3().to_a());
}

#[tokio::test]
async fn result__test_first_returns_first_row_as_a_hash() {
    let _cx = Cx::new(&[]).await;
    let result = rows_3();
    check("L33", &result.first());
    check("L35", &result.first_n(1));
    check("L38", &result.first_n(2));
    check("L42", &result.first_n(3));
}

#[tokio::test]
async fn result__test_last_returns_last_row_as_a_hash() {
    let _cx = Cx::new(&[]).await;
    let result = rows_3();
    check("L50", &result.last());
    check("L52", &result.last_n(1));
    check("L55", &result.last_n(2));
    check("L59", &result.last_n(3));
}

#[tokio::test]
async fn result__test_each_with_block_returns_row_hashes() {
    let _cx = Cx::new(&[]).await;
    for row in rows_3().iter() {
        check("L68", &row.keys());
    }
}

#[tokio::test]
async fn result__test_each_without_block_returns_an_enumerator() {
    let _cx = Cx::new(&[]).await;
    for (index, row) in rows_3().iter().enumerate() {
        check("L74", &row.keys());
        let class = i64::try_from(index).map_or("?", |_| "Integer");
        check("L75", &serde_json::json!({ "__class": class }));
    }
}

#[tokio::test]
async fn result__test_each_without_block_returns_a_sized_enumerator() {
    let _cx = Cx::new(&[]).await;
    check("L80", &rows_3().iter().len());
}

#[tokio::test]
async fn result__test_each_when_two_columns_have_the_same_name() {
    let _cx = Cx::new(&[]).await;
    let text = |s: &str| Cast::Text(s.into());
    let result = ResultSet::new(
        vec!["foo".to_owned(), "foo".to_owned()],
        (0..3).map(|_| vec![text("col 1"), text("col 2")]).collect(),
        Vec::new(),
    );
    check("L126", &result.columns().len());
    for row in result.iter() {
        check("L128", &row.len());
        check("L129", &row.get("foo"));
    }
}

#[tokio::test]
async fn result__test_dup_preserve_all_attributes() {
    let _cx = Cx::new(&[]).await;
    let a = rows_3();
    let b = a.clone();
    check("L137", &as_object(b.column_types()));
    check("L138", &b.columns());
    check("L139", &b.rows());
    check("L140", &as_object(b.column_indexes()));
    check("L141", &b.affected_rows());
    // `b = b.dup`, once more.
    #[allow(clippy::redundant_clone, reason = "the second copy is the subject")]
    let b = b.clone();
    check("L146", &as_object(b.column_types()));
    check("L147", &b.columns());
    check("L148", &b.rows());
    check("L149", &as_object(b.column_indexes()));
    check("L150", &b.affected_rows());
}
