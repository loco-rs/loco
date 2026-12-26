//! `ar::*` modules of layer 1 (D268). One `#[path]` line per `loco-orm-conformance/src/ar/<x>.rs`.

pub use loco_orm_conformance_core::ar::*;

/// Unit AS (D204): the `associations_test` preloader-by-class models (`src/ar/as_.rs`).
#[path = "../../../src/ar/as_.rs"]
pub mod as_;

#[path = "../../../src/ar/aw.rs"]
pub mod aw;

/// Unit CD (D197): the polymorphic counter and the `Car` counters (`src/ar/cd.rs`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[path = "../../../src/ar/cd.rs"]
pub mod cd;

#[path = "../../../src/ar/dj.rs"]
pub mod dj;

#[path = "../../../src/ar/ep.rs"]
pub mod ep;

/// Unit FC (D198): the `finder_test` / `calculations_test` remainder models (`src/ar/fc.rs`).
#[path = "../../../src/ar/fc.rs"]
pub mod fc;

/// Unit FC (D198): the `persistence_test` remainder models (`src/ar/fcp.rs`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[path = "../../../src/ar/fcp.rs"]
pub mod fcp;

/// Unit HM (D201): the `has_many_associations_test` remainder models (`src/ar/hm.rs`).
#[path = "../../../src/ar/hm.rs"]
pub mod hm;

/// Unit LT (D189): the `locking_test` / `timestamp_test` remainder models (`src/ar/lt.rs`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[path = "../../../src/ar/lt.rs"]
pub mod lt;

/// Unit MG (D229): the migration DDL remainders (`src/ar/mg.rs`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[path = "../../../src/ar/mg.rs"]
pub mod mg;

/// Unit PL (D207): the standalone preloader and optional polymorphic models (`src/ar/pl.rs`).
#[path = "../../../src/ar/pl.rs"]
pub mod pl;

/// Unit QL (D230): query logs, statement cache, index-aware uniqueness (`src/ar/ql.rs`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[path = "../../../src/ar/ql.rs"]
pub mod ql;

#[path = "../../../src/ar/rq.rs"]
pub mod rq;

#[path = "assoc_mods.rs"]
pub mod assoc;
