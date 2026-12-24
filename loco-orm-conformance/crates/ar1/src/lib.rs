//! Conformance suite, model layer 1 (D268). Files live in `loco-orm-conformance/src/ar/`; this
//! crate declares them with `#[path]`. Register a new model file in the lowest layer that
//! holds everything it references. Modules of lower layers are re-exported, so
//! `crate::ar::assoc::t3` resolves in every layer.
#![allow(
    missing_docs,
    unused_imports,
    async_fn_in_trait,
    reason = "test models: a module re-exports what the tests of its Rails file use, and nothing outside this workspace calls them"
)]

pub use loco_orm_conformance_core::*;

/// Arel visitor/node models (13), moved out of the core crate to keep it small.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[path = "../../../src/arel.rs"]
pub mod arel;

// `ar` and `ar::assoc` are files of this crate (not inline modules) so `#[path]` stays relative to `src/`.
#[path = "ar_mods.rs"]
pub mod ar;
