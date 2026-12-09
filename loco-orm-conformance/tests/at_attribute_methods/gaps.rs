//! Rows triaged to a known gap (D254); see `research/orm-eval/state/GAPS-PP.md`.
use loco_orm_conformance::oracle::{known_gap, Dialect};

fn gap(slug: &str) -> bool {
    known_gap(Dialect::Sqlite, slug) || known_gap(Dialect::Postgres, slug)
}

/// Parked with the D427 oracle re-record: the trace holds epoch-derived (volatile) values, so
/// a port would be hollow under `ORACLE_PERTURB` (D531).
#[tokio::test]
async fn attribute_methods__test_time_zone_aware_custom_attributes() {
    if gap("timestamp-volatile") {
        return;
    }
    unreachable!("known gap: timestamp-volatile");
}
