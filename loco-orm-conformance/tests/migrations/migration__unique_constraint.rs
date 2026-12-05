//! `migration/unique_constraint_test.rb` (PostgreSQL only).
//!
//! loco-orm has no `UNIQUE` *constraint* DDL (`add_unique_constraint`, `t.unique_constraint`,
//! deferrable constraints): a unique key is a unique index (`IndexBuilder::unique`). The
//! reflection side exists (`db.schema().unique_constraints`), but these two rows build their
//! table through that DDL, so they are gaps (`unique-constraint-ddl`, `reflect-schema-qualified`).
use loco_orm_conformance::oracle::Dialect;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn migration__unique_constraint__test_unique_constraints() {
    if rails_skipped() {
        return;
    }
    if known_gap(Dialect::Postgres, "unique-constraint-ddl") {
        return;
    }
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
