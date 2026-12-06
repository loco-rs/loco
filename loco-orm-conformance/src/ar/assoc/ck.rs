//! Unit CK (D187): composite primary keys. `Cpk::Order` (`cpk/order.rb`) declares
//! `self.primary_key = [:shop_id, :id]` over a table whose schema has `id` as the only key;
//! the generated `CpkOrder` keeps the schema's view, this is the model's.
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `Cpk::Order`: keyed by `(shop_id, id)`, the struct listing the key fields in that order.
#[model(table = "cpk_orders", key = (shop_id, id))]
pub struct CkOrder {
    pub shop_id: i32,
    pub id: i64,
    pub status: Option<String>,
    #[column(default)]
    pub books_count: Option<i32>,
    #[timestamp(none)]
    pub created_at: NaiveDateTime,
    #[timestamp(none)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(CkOrder);
