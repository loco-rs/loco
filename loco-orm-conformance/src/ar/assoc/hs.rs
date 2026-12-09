//! Unit CB (D128): `Sink` / `Kitchen` / `Source` of `has_and_belongs_to_many_associations_test.rb`
//! (`test_has_and_belongs_to_many_with_belongs_to`), over the schema's `sinks`, `kitchens`,
//! `humans` and the `edges` join table.
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `Kitchen`: `has_one :sink`.
#[model(table = "kitchens")]
#[has_one(sink: HsSink, foreign_key = kitchen_id)]
pub struct HsKitchen {
    pub id: Id<HsKitchen>,
}
crate::ser_model!(HsKitchen);

/// `Source`: a `Human` row (`self.table_name = "humans"`).
#[model(table = "humans")]
pub struct HsSource {
    pub id: Id<HsSource>,
    pub name: Option<String>,
}
crate::ser_model!(HsSource);

/// `Sink`: `belongs_to :kitchen`, `has_and_belongs_to_many :sources, join_table: "edges",
/// foreign_key: "sink_id", association_foreign_key: "source_id"`.
#[model(table = "sinks")]
#[belongs_to(kitchen: HsKitchen, foreign_key = kitchen_id)]
#[has_and_belongs_to_many(sources: HsSource, join_table = "edges", foreign_key = "sink_id", association_foreign_key = "source_id")]
pub struct HsSink {
    pub id: Id<HsSink>,
    pub kitchen_id: Option<Id<HsKitchen>>,
}
crate::ser_model!(HsSink);
