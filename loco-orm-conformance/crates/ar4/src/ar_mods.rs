//! `ar::*` modules of layer 4 (D268). One `#[path]` line per `loco-orm-conformance/src/ar/<x>.rs`.

pub use loco_orm_conformance_ar3::ar::*;

#[path = "../../../src/ar/ab.rs"]
pub mod ab;

/// Unit DT (D235): delegated types (`src/ar/dt.rs`).
#[path = "../../../src/ar/dt.rs"]
pub mod dt;

#[path = "../../../src/ar/dy.rs"]
pub mod dy;

#[path = "../../../src/ar/eg.rs"]
pub mod eg;

#[path = "../../../src/ar/hc.rs"]
pub mod hc;

/// Unit HT (D202): the `has_many_through_associations_test` remainder models (`src/ar/ht.rs`).
#[path = "../../../src/ar/ht.rs"]
pub mod ht;

/// Unit IN (D451): `Author`'s preconfigured-includes associations (`src/ar/inc.rs`).
#[path = "../../../src/ar/inc.rs"]
pub mod inc;

#[path = "../../../src/ar/ij.rs"]
pub mod ij;

#[path = "../../../src/ar/js.rs"]
pub mod js;

#[path = "../../../src/ar/pk.rs"]
pub mod pk;

/// Unit RR (D219): record-level persistence models (`src/ar/rr.rs`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[path = "../../../src/ar/rr.rs"]
pub mod rr;

#[path = "assoc_mods.rs"]
pub mod assoc;

/// The models of `activerecord/test/activejob/destroy_association_async_test.rb` (`src/ar/aj.rs`).
#[path = "../../../src/ar/aj.rs"]
pub mod aj;
/// Unit KQ (D251): composite keys and query_constraints (`src/ar/kq.rs`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[path = "../../../src/ar/kq.rs"]
pub mod kq;
