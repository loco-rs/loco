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

