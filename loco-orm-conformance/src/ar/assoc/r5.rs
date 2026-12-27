//! Unit R5 (D181): models of the `relations_test` remainder.
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `Subscriber` (`subscriber.rb`): `self.primary_key = "nick"`; the table also carries an
/// `id` column and two counters, which the whole-record serialisation lists.
#[model(table_name = "subscribers")]
pub struct RSubscriber {
    #[primary_key]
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
    #[allow(
        clippy::cast_possible_truncation,
        reason = "the value is a small non-negative test count or fixture number; the cast cannot truncate on any target the suite runs on"
    )]
    #[allow(
        clippy::cast_sign_loss,
        reason = "the value is a small non-negative test count or fixture number"
    )]
    fn ser(&self) -> serde_json::Value {
        let mut v = crate::ser::record(&self.0);
        if let Some(status) = v["attributes"]["status"].as_i64() {
            v["attributes"]["status"] = serde_json::json!(["active", "suspended"][status as usize]);
        }
        v["attributes"]["metadata"] = serde_json::Value::Null;
        v
    }
}

/// `Developer` (`developer.rb`): `ignored_columns = [:first_name, :last_name]`, so the whole
/// record has the columns Rails reads.
#[model(table_name = "developers")]
pub struct RDeveloper {
    pub id: Id<RDeveloper>,
    pub name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
    pub firm_id: Option<i64>,
    pub mentor_id: Option<i32>,
    pub legacy_created_at: Option<NaiveDateTime>,
    pub legacy_updated_at: Option<NaiveDateTime>,
    pub legacy_created_on: Option<NaiveDateTime>,
    pub legacy_updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(RDeveloper);
