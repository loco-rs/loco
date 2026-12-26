//! `ar::assoc::*` modules of layer 4 (D268). One `#[path]` line per `loco-orm-conformance/src/ar/assoc/<x>.rs`.

pub use loco_orm_conformance_ar3::ar::assoc::*;

/// Unit B2: the `belongs_to_associations_test` remainder (`src/ar/assoc/b2.rs`).
#[path = "../../../src/ar/assoc/b2.rs"]
pub mod b2;

#[path = "../../../src/ar/assoc/ck.rs"]
pub mod ck;

#[path = "../../../src/ar/assoc/e3.rs"]
pub mod e3;

#[path = "../../../src/ar/assoc/e4.rs"]
pub mod e4;

/// Unit HB: reflection and habtm models (`src/ar/assoc/hb.rs`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[path = "../../../src/ar/assoc/hb.rs"]
pub mod hb;

#[path = "../../../src/ar/assoc/k1.rs"]
pub mod k1;

/// Unit NQ (D264): association reads Rails guarantees in memory (`src/ar/assoc/nq.rs`).
#[path = "../../../src/ar/assoc/nq.rs"]
pub mod nq;

#[path = "../../../src/ar/assoc/q6.rs"]
pub mod q6;

#[path = "../../../src/ar/assoc/w2.rs"]
pub mod w2;

/// Unit HY: models of the hygiene pass (`src/ar/assoc/hy.rs`).
#[path = "../../../src/ar/assoc/hy.rs"]
pub mod hy;

/// Unit AG (D392): association write models (`src/ar/assoc/ag.rs`).
#[path = "../../../src/ar/assoc/ag.rs"]
pub mod ag;

/// Unit SR (D393 addendum): models of the grouped second-level preload rows (`src/ar/assoc/sr.rs`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[path = "../../../src/ar/assoc/sr.rs"]
pub mod sr;

/// Unit AG (D416): models whose hooks build children (`src/ar/assoc/bk.rs`).
#[path = "../../../src/ar/assoc/bk.rs"]
pub mod bk;
/// Unit QR (D449): nested preloads under a polymorphic reference (`src/ar/assoc/mp.rs`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[path = "../../../src/ar/assoc/mp.rs"]
pub mod mp;
/// Unit QR (D449c): rows that already carry loaded levels (`src/ar/assoc/pl.rs`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[path = "../../../src/ar/assoc/pl.rs"]
pub mod pl;

/// Unit CB (D460): association callbacks on a stored owner (`src/ar/assoc/cb.rs`).
#[path = "../../../src/ar/assoc/cb.rs"]
pub mod cb;

/// Unit MG (D458): scopes that narrow the select list (`src/ar/assoc/mg.rs`).
#[path = "../../../src/ar/assoc/mg.rs"]
pub mod mg;

/// Unit PY (D530): polymorphic change tracking and a column type hook (`src/ar/assoc/py.rs`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[path = "../../../src/ar/assoc/py.rs"]
pub mod py;

/// Unit XD: models for the preload-grouping rows (`src/ar/assoc/xd.rs`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[path = "../../../src/ar/assoc/xd.rs"]
pub mod xd;

/// Unit EA (D525-D529): aliased eager loads and association grouping (`src/ar/assoc/ea.rs`).
#[path = "../../../src/ar/assoc/ea.rs"]
pub mod ea;

/// Unit CB (D128): `Sink` habtm `Source` with a `belongs_to :kitchen` (`src/ar/assoc/hs.rs`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[path = "../../../src/ar/assoc/hs.rs"]
pub mod hs;

/// Unit XQ (D3601): the `core_test` inspect models (`src/ar/assoc/xq.rs`).
#[path = "../../../src/ar/assoc/xq.rs"]
pub mod xq;

/// Unit XI (D2807): the strict-loading audit models (`src/ar/assoc/xi.rs`).
#[path = "../../../src/ar/assoc/xi.rs"]
pub mod xi;

/// Unit XG: virtual-attribute models of `dirty_test.rb` (`src/ar/assoc/xg.rs`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[path = "../../../src/ar/assoc/xg.rs"]
pub mod xg;

/// Unit XC (D2226): raw SQL text inside association scopes (`src/ar/assoc/xc.rs`).
#[path = "../../../src/ar/assoc/xc.rs"]
pub mod xc;

/// Unit XF: a graph that refers to a sibling attachment (`src/ar/assoc/xf2.rs`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[path = "../../../src/ar/assoc/xf2.rs"]
pub mod xf2;

/// Unit XC (D2227): module-nested reflection targets (`src/ar/assoc/xc_reflection.rs`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[path = "../../../src/ar/assoc/xc_reflection.rs"]
pub mod xc_reflection;

/// Models of the strict-loading rows that read lazily (`src/ar/assoc/sl.rs`).
#[path = "../../../src/ar/assoc/sl.rs"]
pub mod sl;
