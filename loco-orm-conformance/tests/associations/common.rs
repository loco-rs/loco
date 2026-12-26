//! Shared by the association ports.
use loco_orm_conformance::oracle::{known_gap, Dialect};

/// A row whose Rails test needs something loco-orm lacks: the port stops on both dialects
/// and the report records the gap (`research/orm-eval/state/GAPS-PP.md`).
pub fn gap(slug: &str) -> bool {
    known_gap(Dialect::Sqlite, slug) || known_gap(Dialect::Postgres, slug)
}

/// A Rails relation compared with `assert_equal`, as the oracle records it: the class and the
/// records, in the order read.
#[allow(dead_code)]
pub fn relation<T: loco_orm_conformance::ser::Ser>(
    class: &str,
    rows: &loco_orm::Result<Vec<T>>,
) -> serde_json::Value {
    use loco_orm_conformance::ser::Ser;
    serde_json::json!({ "__relation": class, "records": rows.ser() })
}

/// A loaded row as its plain record (a relation read seeds the owner it came from).
#[allow(dead_code)]
pub fn model_of<R: loco_orm::__private::LoadedRow>(row: R) -> R::Model {
    row.split().0
}

/// Loaded rows as plain records.
#[allow(dead_code)]
pub fn models_of<R: loco_orm::__private::LoadedRow>(
    rows: impl IntoIterator<Item = R>,
) -> Vec<R::Model> {
    rows.into_iter().map(model_of).collect()
}

/// An unsaved record (Rails `Model.new` / `collection.build`) as `assert_equal` records it: the
/// columns the shape sets, the rest at the schema's default, `nil` for none.
#[allow(dead_code)]
pub async fn new_record<M: loco_orm::Model, E: loco_orm::Executor>(
    built: &loco_orm::write::Built<M>,
    db: &E,
) -> serde_json::Value {
    use loco_orm::migrate::reflect::{DbDefault, Reflect};
    let columns = db.schema().columns(M::TABLE).await.unwrap_or_default();
    let mut attrs = serde_json::Map::new();
    for col in M::COLUMNS {
        let set = built
            .__set_values()
            .iter()
            .rev()
            .find(|(n, _)| *n == col.name);
        let value = match set {
            Some((_, bind)) => loco_orm_conformance::ser::bind(bind),
            None => match columns
                .iter()
                .find(|c| c.name == col.name)
                .and_then(|c| c.default.clone())
            {
                Some(DbDefault::Literal(text)) => text.parse::<i64>().map_or_else(
                    |_| serde_json::json!(text),
                    |n| {
                        loco_orm_conformance::int_enums::enum_name(M::TABLE, col.name, n)
                            .map_or_else(|| serde_json::json!(n), |name| serde_json::json!(name))
                    },
                ),
                _ => serde_json::Value::Null,
            },
        };
        attrs.insert(col.name.to_owned(), value);
    }
    serde_json::json!({ "__record": M::NAME, "attributes": attrs })
}

/// The unsaved targets a graph holds under a relation, as [`new_record`] writes a record built from `shape`
/// (a [`check_member`](loco_orm_conformance::oracle::check_member) collection).
#[allow(dead_code)]
pub async fn drafts_of<M: loco_orm::Model, E: loco_orm::Executor>(
    targets: &[loco_orm::write::Attached<'_, M>],
    built: &loco_orm::write::Built<M>,
    db: &E,
) -> Vec<serde_json::Value> {
    let record = new_record(built, db).await;
    let unsaved = targets.iter().filter(|t| t.new_record());
    unsaved.map(|_| record.clone()).collect()
}
