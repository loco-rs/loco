//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use serde_json::Value;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("01", |db| Box::pin(crate::steps_r::s01(db))),
    ("02", |db| Box::pin(crate::steps_r::s02(db))),
    ("03", |db| Box::pin(crate::steps_r::s03(db))),
    ("04", |db| Box::pin(crate::steps_r::s04(db))),
    ("05", |db| Box::pin(crate::steps_r::s05(db))),
    ("06", |db| Box::pin(crate::steps_r::s06(db))),
    ("07", |db| Box::pin(crate::steps_r::s07(db))),
    ("08", |db| Box::pin(crate::steps_r::s08(db))),
    ("09", |db| Box::pin(crate::steps_r::s09(db))),
    ("10", |db| Box::pin(crate::steps_r::s10(db))),
    ("11", |db| Box::pin(crate::steps_r::s11(db))),
    ("12", |db| Box::pin(crate::steps_r::s12(db))),
    ("13", |db| Box::pin(crate::steps_r::s13(db))),
    ("14", |db| Box::pin(crate::steps_r::s14(db))),
    ("15", |db| Box::pin(crate::steps_r::s15(db))),
    ("16", |db| Box::pin(crate::steps_r::s16(db))),
    ("17", |db| Box::pin(crate::steps_r::s17(db))),
    ("18", |db| Box::pin(crate::steps_r::s18(db))),
    ("19", |db| Box::pin(crate::steps_r::s19(db))),
    ("20", |db| Box::pin(crate::steps_r::s20(db))),
    ("21", |db| Box::pin(crate::steps_r::s21(db))),
    ("22", |db| Box::pin(crate::steps_w::s22(db))),
    ("23", |db| Box::pin(crate::steps_w::s23(db))),
    ("24", |db| Box::pin(crate::steps_w::s24(db))),
    ("25", |db| Box::pin(crate::steps_w::s25(db))),
    ("26", |db| Box::pin(crate::steps_w::s26(db))),
    ("27", |db| Box::pin(crate::steps_w::s27(db))),
    ("28", |db| Box::pin(crate::steps_w::s28(db))),
    ("29", |db| Box::pin(crate::steps_w::s29(db))),
    ("30", |db| Box::pin(crate::steps_w::s30(db))),
    ("31", |db| Box::pin(crate::steps_w::s31(db))),
    ("36", |db| Box::pin(crate::steps_w::s36(db))),
    ("37", |db| Box::pin(crate::steps_w::s37(db))),
    ("38", |db| Box::pin(crate::steps_w::s38(db))),
    ("39", |db| Box::pin(crate::steps_w::s39(db))),
    ("40", |db| Box::pin(crate::steps_w::s40(db))),
    ("41", |db| Box::pin(crate::steps_w::s41(db))),
    ("42", |db| Box::pin(crate::steps_w::s42(db))),
    ("43", |db| Box::pin(crate::steps_w::s43(db))),
    ("32", |db| Box::pin(crate::steps_c::s32(db))),
    ("33", |db| Box::pin(crate::steps_c::s33(db))),
    ("34", |db| Box::pin(crate::steps_c::s34(db))),
    ("44", |db| Box::pin(crate::steps_w::s44(db))),
    ("45", |db| Box::pin(crate::steps_c::s45(db))),
];

