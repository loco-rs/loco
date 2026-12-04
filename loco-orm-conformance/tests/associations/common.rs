//! Shared by the association ports.
use loco_orm_conformance::oracle::{known_gap, Dialect};

/// A row whose Rails test needs something loco-orm lacks: the port stops on both dialects
/// and the report records the gap (`research/orm-eval/state/GAPS-PP.md`).
pub fn gap(slug: &str) -> bool {
    known_gap(Dialect::Sqlite, slug) || known_gap(Dialect::Postgres, slug)
}
