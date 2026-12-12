//! `ar::*` modules compiled in the core crate (D268).

pub use crate::ar_base::*;

#[path = "../../../src/ar/rt.rs"]
pub mod rt;

#[path = "assoc_mods.rs"]
pub mod assoc;
