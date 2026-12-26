//! `ar::assoc::*` modules of layer 3 (D268). One `#[path]` line per `loco-orm-conformance/src/ar/assoc/<x>.rs`.

pub use loco_orm_conformance_ar2::ar::assoc::*;

/// Unit AH: polymorphic references that name their own columns (`src/ar/assoc/ah.rs`).
#[path = "../../../src/ar/assoc/ah.rs"]
pub mod ah;

/// Unit C2: the collection-write models (`src/ar/assoc/c2.rs`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[path = "../../../src/ar/assoc/c2.rs"]
pub mod c2;

#[path = "../../../src/ar/assoc/c3.rs"]
pub mod c3;

/// Unit I2: the counter-cache models (`src/ar/assoc/i2.rs`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[path = "../../../src/ar/assoc/i2.rs"]
pub mod i2;

#[path = "../../../src/ar/assoc/n1.rs"]
pub mod n1;

#[path = "../../../src/ar/assoc/q5b.rs"]
pub mod q5b;

#[path = "../../../src/ar/assoc/r1.rs"]
pub mod r1;

/// Unit R2: the relation-state models (`src/ar/assoc/r2.rs`).
#[path = "../../../src/ar/assoc/r2.rs"]
pub mod r2;

#[path = "../../../src/ar/assoc/r5.rs"]
pub mod r5;

/// Unit S2: schema-reflection helpers (`src/ar/assoc/s2.rs`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[path = "../../../src/ar/assoc/s2.rs"]
pub mod s2;

/// Unit T3: the STI families of the deferred `sti` rows (`src/ar/assoc/t3.rs`).
#[path = "../../../src/ar/assoc/t3.rs"]
pub mod t3;

#[path = "../../../src/ar/assoc/v1.rs"]
pub mod v1;

/// Unit Z1: the deprecated-association (`DATS`) models (`src/ar/assoc/z1.rs`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[path = "../../../src/ar/assoc/z1.rs"]
pub mod z1;

/// Unit SX: through-link conditions, inverse over a through, default-scope includes (`src/ar/assoc/sx.rs`).
#[path = "../../../src/ar/assoc/sx.rs"]
pub mod sx;
