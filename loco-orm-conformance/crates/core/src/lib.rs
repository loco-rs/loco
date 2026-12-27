//! Conformance suite, core layer (D268): the harness (`db`, `oracle`, `sql`, `ser`, ...), the
//! generated `schema` / `fixtures` and the `ar` root models. The files live in
//! `loco-orm-conformance/src/`; this crate only declares them. The layers above
//! (`loco-orm-conformance-ar1` .. `-ar4`) hold the hand-written `ar` models.
//!
//! The Rails-oracle checks read `manifest/`, `oracle/` and `fixtures/` of the
//! `loco-orm-conformance` package, two directories up from this crate.

/// Raw schema reflection for the migrations area (D66.1).
#[path = "../../../src/catalog.rs"]
pub mod catalog;
#[path = "../../../src/db.rs"]
pub mod db;
#[path = "../../../src/grouped.rs"]
pub mod grouped;
#[path = "../../../src/int_enums.rs"]
pub mod int_enums;
/// The migrations-area harness: scratch database, steps, recorder projections.
#[path = "../../../src/mig.rs"]
pub mod mig;
/// Rails command shapes for recorded operations.
#[path = "../../../src/mig_rec.rs"]
pub mod mig_rec;
#[path = "../../../src/oracle.rs"]
pub mod oracle;
#[path = "../../../src/ser.rs"]
pub mod ser;
/// `Ser` impls for `loco_orm` types (orphan rule).
#[path = "../../../src/ser_foreign.rs"]
pub mod ser_foreign;
#[path = "../../../src/sql.rs"]
pub mod sql;

/// One `#[model]` skeleton per table of the Rails test schema (no relations yet).
#[allow(clippy::pedantic, clippy::nursery)] // generated
#[path = "../../../src/schema/mod.rs"]
pub mod schema;

/// Fixture label to id constants, one module per Rails fixture set.
#[allow(non_snake_case, clippy::pedantic, clippy::nursery)] // generated
#[path = "../../../src/fixtures/mod.rs"]
pub mod fixtures;

/// Every generated skeleton by struct name.
pub use schema::all as models;

pub use db::Cx;

/// What a conformance test file imports.
pub mod prelude {
    pub use crate::db::Cx;
    pub use crate::grouped;
    pub use crate::mig::Sym;
    pub use crate::oracle::{
        check, check_async, check_err, check_errors, check_held, check_in_delta, check_instant_set,
        check_instants, check_match, check_node_sql, check_raised, check_raises,
        check_random_differs, check_random_set, check_relation_sql, check_sql, check_sql_head,
        check_sql_own, check_sql_pinned, check_sql_tail, check_subject_sql, check_unordered,
        known_gap, rails_skipped, Instants,
    };
    pub use crate::ser::Ser;
    pub use crate::sql::{capture, Sql};
    pub use loco_orm::prelude::*;
    pub use loco_orm::sql::*;
    // The names that left loco-orm's prelude (they are still at the crate root); the
    // ported files use them freely.
    pub use loco_orm::{
        has_inverse, inverse_of, Batch, BatchOrder, CacheHit, CacheStats, Cached, Clause,
        Collection, Column, Connection, Destroy, Dialect, Graph, Include, Keyed, LikePattern,
        Loading, Model, NestedMany, Primary, RelationInfo, Replica, Savepoint, StiWithin,
        TableAlias, Writable,
    };
}

// `src/ar.rs`: the root models of `ar` and the inline `assoc` items (`Company`, `Account`, ...).
#[path = "../../../src/ar.rs"]
mod ar_base;

// Modules whose coherence needs force them into this crate (D268): `rt`, `a5` and `s1` have `#[polymorphic]` on skeleton
// models of `schema` or on `ar.rs` models; a morph target in another crate breaks the macro's
// `From<<T as Keyed>::Key>` impl (E0119), so the target and the morph model share a crate.
#[path = "ar_mods.rs"]
pub mod ar;
