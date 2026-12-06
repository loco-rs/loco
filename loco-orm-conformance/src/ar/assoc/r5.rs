//! Unit R5 (D181): models of the `relations_test` remainder.
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `Subscriber` (`subscriber.rb`): `self.primary_key = "nick"`; the table also carries an
/// `id` column and two counters, which the whole-record serialisation lists.
#[model(table = "subscribers")]
pub struct RSubscriber {
    #[key]
    pub nick: String,
    pub name: Option<String>,
    #[column(name = "id")]
    pub id_: Option<i32>,
    #[column(default)]
    pub books_count: i32,
    #[column(default)]
    pub update_count: i32,
}
crate::ser_model!(RSubscriber);

/// A `companies` row as Rails records a `DependentFirm`: `enum :status, [:active, :suspended]`
/// shows the name, and the virtual `metadata` attribute (`serialize :metadata`) shows `nil`.
pub struct DependentFirm(pub super::Company);

impl crate::ser::Ser for DependentFirm {
    fn ser(&self) -> serde_json::Value {
        let mut v = crate::ser::record(&self.0);
        if let Some(status) = v["attributes"]["status"].as_i64() {
            v["attributes"]["status"] = serde_json::json!(["active", "suspended"][status as usize]);
        }
        v["attributes"]["metadata"] = serde_json::Value::Null;
        v
    }
}
