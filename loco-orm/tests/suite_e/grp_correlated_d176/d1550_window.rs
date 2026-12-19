//! D1550: `lag_by/lag_or/lead_by/lead_or`, `first_value/last_value`, `ntile` render on both dialects.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::expr::{first_value, lag_by, lag_or, last_value, lead_by, lead_or, ntile, Window};
use loco_orm::prelude::*;
use loco_orm::Dialect;

#[model(table_name = "d1550_events")]
pub struct Ev {
    pub id: Id<Ev>,
    pub stream_id: i64,
    pub seq: i32,
    pub amount: i64,
}

macro_rules! w {
    () => {
        Window::new().partition_by(Ev::stream_id).order(Ev::seq)
    };
}

#[test]
fn renders_on_both_dialects() {
    for d in [Dialect::Postgres, Dialect::Sqlite] {
        let sql = Ev::query()
            .select((
                Ev::id,
                lag_by(Ev::amount, 2).over(w!()),
                lead_or(Ev::amount, 1, 0_i64).over(w!()),
                lag_or(Ev::amount, 1, 0_i64).over(w!()),
                lead_by(Ev::amount, 3).over(w!()),
                first_value(Ev::amount).over(w!()),
                last_value(Ev::amount).over(w!()),
                ntile(4).over(w!()),
            ))
            .to_sql(d)
            .unwrap();
        for f in ["LAG(", "LEAD(", "FIRST_VALUE(", "LAST_VALUE(", "NTILE("] {
            assert!(sql.contains(f), "{d:?}: {f} in {sql}");
        }
        assert!(sql.contains("PARTITION BY"), "{sql}");
    }
}
