//! `ar::*` modules of layer 2 (D268). One `#[path]` line per `loco-orm-conformance/src/ar/<x>.rs`.

pub use loco_orm_conformance_ar1::ar::*;

/// Unit BE (D395): before-hook writes (`src/ar/be.rs`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[path = "../../../src/ar/be.rs"]
pub mod be;

/// Unit SG (D241): signed ids and `generates_token_for` models (`src/ar/sg.rs`).
#[path = "../../../src/ar/sg.rs"]
pub mod sg;

#[path = "../../../src/ar/to.rs"]
pub mod to;

#[path = "../../../src/ar/tx.rs"]
pub mod tx;

/// Unit VA (D221): the validation remainders (`src/ar/va.rs`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[path = "../../../src/ar/va.rs"]
pub mod va;

/// Unit VI (D249): validation and error-message remainders (`src/ar/vi.rs`).
#[path = "../../../src/ar/vi.rs"]
pub mod vi;

#[path = "assoc_mods.rs"]
pub mod assoc;

/// Unit MI (D262): `src/ar/mi.rs`.
#[path = "../../../src/ar/mi.rs"]
pub mod mi;
