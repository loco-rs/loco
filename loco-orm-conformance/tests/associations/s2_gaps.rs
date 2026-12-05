//! Unit S2 (D120): reflection rows with no loco-orm counterpart, recorded as `known_gap`
//! (rows in `research/orm-eval/state/GAPS-PP.md`).
use loco_orm_conformance::oracle::Dialect;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn associations__test_has_many_association_redefinition_reflections_should_differ_and_not_inherited() {
    if rails_skipped() {
        return;
    }
    if known_gap(Dialect::Sqlite, "reflection-objects") {
        return;
    }
    if known_gap(Dialect::Postgres, "reflection-objects") {
        return;
    }
}

#[tokio::test]
async fn associations__test_belongs_to_association_redefinition_reflections_should_differ_and_not_inherited() {
    if rails_skipped() {
        return;
    }
    if known_gap(Dialect::Sqlite, "reflection-objects") {
        return;
    }
    if known_gap(Dialect::Postgres, "reflection-objects") {
        return;
    }
}

#[tokio::test]
async fn associations__test_has_one_association_redefinition_reflections_should_differ_and_not_inherited() {
    if rails_skipped() {
        return;
    }
    if known_gap(Dialect::Sqlite, "reflection-objects") {
        return;
    }
    if known_gap(Dialect::Postgres, "reflection-objects") {
        return;
    }
}
