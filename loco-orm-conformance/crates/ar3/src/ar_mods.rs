//! `ar::*` modules of layer 3 (D268). One `#[path]` line per `loco-orm-conformance/src/ar/<x>.rs`.

pub use loco_orm_conformance_ar2::ar::*;

#[path = "../../../src/ar/au.rs"]
pub mod au;

#[path = "../../../src/ar/cr.rs"]
pub mod cr;

#[path = "../../../src/ar/ds.rs"]
pub mod ds;

#[path = "../../../src/ar/ms.rs"]
pub mod ms;

/// Unit NA (D194): the `has_one_through_associations_test` / `nested_attributes_test` remainder models (`src/ar/na.rs`).
#[path = "../../../src/ar/na.rs"]
pub mod na;

/// Unit SC (D193): scoping and inverse remainders (`src/ar/sc.rs`).
#[path = "../../../src/ar/sc.rs"]
pub mod sc;

#[path = "assoc_mods.rs"]
pub mod assoc;
