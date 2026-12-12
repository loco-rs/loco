//! `ar::assoc::*` modules compiled in the core crate (D268).

pub use crate::ar_base::assoc::*;

#[path = "../../../src/ar/assoc/a5.rs"]
pub mod a5;

#[path = "../../../src/ar/assoc/s1.rs"]
pub mod s1;

#[path = "../../../src/ar/assoc/xn.rs"]
pub mod xn;

/// Unit XF: autosave over a `has_one :through` (`src/ar/assoc/xf3.rs`).
#[path = "../../../src/ar/assoc/xf3.rs"]
pub mod xf3;
