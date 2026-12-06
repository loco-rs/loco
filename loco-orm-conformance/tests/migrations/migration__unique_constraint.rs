//! `migration/unique_constraint_test.rb` (PostgreSQL only).
//!
//! loco-orm has no `UNIQUE` *constraint* DDL (`add_unique_constraint`, `t.unique_constraint`,
//! deferrable constraints): a unique key is a unique index (`IndexBuilder::unique`). The
//! reflection side exists (`db.schema().unique_constraints`), and the PostgreSQL fixture
//! `test_unique_constraints` already carries the four constraints, so `test_unique_constraints`
//! reads them. The schema-scoped row is a gap (`reflect-schema-qualified`).
use loco_orm_conformance::mig::Sym;
use loco_orm_conformance::oracle::Dialect;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn migration__unique_constraint__test_unique_constraints() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let all = tx
        .schema()
        .unique_constraints("test_unique_constraints")
        .await
        .unwrap_or_else(|e| panic!("unique_constraints: {e}"));
    check("L49", &all.len());
    let named = |name: &str| all.iter().find(|c| c.name == name);

    let c = named("test_unique_constraints_position_deferrable_false");
    check("L55", &c.map(|c| c.table.clone()));
    check("L56", &c.map(|c| c.name.clone()));
    check("L57", &c.map(|c| c.columns.clone()));
    check("L58", &c.map(|c| c.deferrable));

    // `deferrable: :immediate` is deferrable and not initially deferred; `:deferred` is.
    let c = named("test_unique_constraints_position_deferrable_immediate");
    check("L55#1", &c.map(|c| c.table.clone()));
    check("L56#1", &c.map(|c| c.name.clone()));
    check("L57#1", &c.map(|c| c.columns.clone()));
    check(
        "L58#1",
        &c.map(|c| {
            Sym::new(if c.deferrable && !c.initially_deferred {
                "immediate"
            } else {
                "other"
            })
        }),
    );

    let c = named("test_unique_constraints_position_deferrable_deferred");
    check("L55#2", &c.map(|c| c.table.clone()));
    check("L56#2", &c.map(|c| c.name.clone()));
    check("L57#2", &c.map(|c| c.columns.clone()));
    check(
        "L58#2",
        &c.map(|c| {
            Sym::new(if c.deferrable && c.initially_deferred {
                "deferred"
            } else {
                "other"
            })
        }),
    );

    let c = named("test_unique_constraints_position_nulls_not_distinct");
    check("L63", &c.map(|c| c.table.clone()));
    check("L64", &c.map(|c| c.name.clone()));
    check("L65", &c.map(|c| c.columns.clone()));
    check("L66", &c.map(|c| c.nulls_not_distinct));
}

#[tokio::test]
async fn migration__unique_constraint__test_unique_constraints_scoped_to_schemas() {
    if rails_skipped() {
        return;
    }
    if known_gap(Dialect::Postgres, "reflect-schema-qualified") {
        return;
    }
}
