//! `ar::assoc::*` modules of layer 2 (D268). One `#[path]` line per `loco-orm-conformance/src/ar/assoc/<x>.rs`.

pub use loco_orm_conformance_ar1::ar::assoc::*;

/// Unit A2: the autosave models (`src/ar/assoc/a2.rs`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[path = "../../../src/ar/assoc/a2.rs"]
pub mod a2;

#[path = "../../../src/ar/assoc/a3.rs"]
pub mod a3;

#[path = "../../../src/ar/assoc/a6.rs"]
pub mod a6;

/// Unit C1: the collection-proxy models (`src/ar/assoc/c1.rs`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[path = "../../../src/ar/assoc/c1.rs"]
pub mod c1;

/// Unit D2: the dirty, persistence and transaction-callback models (`src/ar/assoc/d2.rs`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[path = "../../../src/ar/assoc/d2.rs"]
pub mod d2;

#[path = "../../../src/ar/assoc/en.rs"]
pub mod en;

/// Unit F2: the has_many fixture models (`src/ar/assoc/f2.rs`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[path = "../../../src/ar/assoc/f2.rs"]
pub mod f2;

/// Unit F3: the eager-load fixture models (`src/ar/assoc/f3.rs`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[path = "../../../src/ar/assoc/f3.rs"]
pub mod f3;

#[path = "../../../src/ar/assoc/g2.rs"]
pub mod g2;

#[path = "../../../src/ar/assoc/h1.rs"]
pub mod h1;

/// Unit H3: the annotated-association and string-keyed has_many models (`src/ar/assoc/h3.rs`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[path = "../../../src/ar/assoc/h3.rs"]
pub mod h3;

#[path = "../../../src/ar/assoc/h4.rs"]
pub mod h4;

/// Unit I1: the `inverse_of` models (`src/ar/assoc/i1.rs`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[path = "../../../src/ar/assoc/i1.rs"]
pub mod i1;

/// Unit I3: the `insert_all` remainder and autosave models (`src/ar/assoc/i3.rs`).
#[path = "../../../src/ar/assoc/i3.rs"]
pub mod i3;

/// Unit L1: the batches, async-load and strict-loading models (`src/ar/assoc/l1.rs`).
#[path = "../../../src/ar/assoc/l1.rs"]
pub mod l1;

/// Unit O1: the nested-oracle through-preload models (`src/ar/assoc/o1.rs`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[path = "../../../src/ar/assoc/o1.rs"]
pub mod o1;

#[path = "../../../src/ar/assoc/p1.rs"]
pub mod p1;

/// Unit R1: the relation-merge models (`src/ar/assoc/r1.rs`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[path = "../../../src/ar/assoc/p3b.rs"]
pub mod p3b;

/// Unit Q2: the query-cache models (`src/ar/assoc/q2.rs`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[path = "../../../src/ar/assoc/q2.rs"]
pub mod q2;

/// Unit Q3: the implicit-order, `composed_of` and alias models (`src/ar/assoc/q3.rs`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[path = "../../../src/ar/assoc/q3.rs"]
pub mod q3;

/// Unit R4: the `where_test` and `update_all_test` models (`src/ar/assoc/r4.rs`).
#[path = "../../../src/ar/assoc/r4.rs"]
pub mod r4;

#[path = "../../../src/ar/assoc/sd.rs"]
pub mod sd;

/// Unit UP: the `Car` / `Bulb` pair of the `has_one` build rows (`src/ar/assoc/up.rs`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[path = "../../../src/ar/assoc/up.rs"]
pub mod up;

#[path = "../../../src/ar/assoc/w1.rs"]
pub mod w1;

#[path = "../../../src/ar/assoc/y1.rs"]
pub mod y1;

#[path = "../../../src/ar/assoc/bm_a.rs"]
pub mod bm_a;

#[path = "../../../src/ar/assoc/bm_b.rs"]
pub mod bm_b;

#[path = "../../../src/ar/assoc/bm_c.rs"]
pub mod bm_c;

#[path = "../../../src/ar/assoc/bm_d.rs"]
pub mod bm_d;

/// Unit SR: models of the `serializable_hash` ports (`src/ar/assoc/sr.rs`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[path = "../../../src/ar/assoc/sr.rs"]
pub mod sr;

/// Unit CW (D459): create-with / built-record models (`src/ar/assoc/cw.rs`).
#[path = "../../../src/ar/assoc/cw.rs"]
pub mod cw;

/// Unit CB (D1200): the `reflection-inverse` models (`src/ar/assoc/ri.rs`).
#[path = "../../../src/ar/assoc/ri.rs"]
pub mod ri;
