//! Unit XN (D3302): models of the R04 rows (assignment casts). `foos(happened_at)` of
//! `date_time_precision_test.rb`'s `test_writing_*` rows.
#![allow(missing_docs)]

use loco_orm::prelude::*;

#[model(table = "foos")]
pub struct XnFoo {
    pub id: Id<XnFoo>,
    pub happened_at: Option<NaiveDateTime>,
}
crate::ser_model!(XnFoo);
