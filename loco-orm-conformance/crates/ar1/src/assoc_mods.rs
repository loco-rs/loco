//! `ar::assoc::*` modules of layer 1 (D268). One `#[path]` line per `loco-orm-conformance/src/ar/assoc/<x>.rs`.

pub use loco_orm_conformance_core::ar::assoc::*;

/// Unit D1: the default-scope models (`src/ar/assoc/d1.rs`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[path = "../../../src/ar/assoc/d1.rs"]
pub mod d1;

/// Unit F1: the association fixture models (`src/ar/assoc/f1.rs`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[path = "../../../src/ar/assoc/f1.rs"]
pub mod f1;

#[path = "../../../src/ar/assoc/j1.rs"]
pub mod j1;

#[path = "../../../src/ar/assoc/n2.rs"]
pub mod n2;

/// Unit XF: nested-attributes models (`src/ar/assoc/xf.rs`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[path = "../../../src/ar/assoc/xf.rs"]
pub mod xf;

/// Unit R3: the scoping and relation-composition models (`src/ar/assoc/r3.rs`).
#[path = "../../../src/ar/assoc/r3.rs"]
pub mod r3;

/// Unit T2: the single-table-inheritance models (`src/ar/assoc/t2.rs`).
#[path = "../../../src/ar/assoc/t2.rs"]
pub mod t2;

/// Unit T4: the has_many :through remainder (`src/ar/assoc/t4.rs`).
#[path = "../../../src/ar/assoc/t4.rs"]
pub mod t4;

/// Unit XO: the foxy-fixtures models (`src/ar/assoc/xo.rs`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[path = "../../../src/ar/assoc/xo.rs"]
pub mod xo;

/// Unit XP: the last fixtures_test.rb models (`src/ar/assoc/xp.rs`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[path = "../../../src/ar/assoc/xp.rs"]
pub mod xp;
