//! Unit BM (D255) models, batch b: `mixin_test`, `reserved_word_test`, `modules_test`,
//! `instrumentation_test` remainders.
#![allow(unused_imports, missing_docs)]
use loco_orm::prelude::*;
use serde_json::{json, Value};

// ---- mixin_test -----------------------------------------------------------------------------------

/// `class Mixin < ActiveRecord::Base`: the `mixins` table with managed stamps.
#[model(table_name = "mixins")]
pub struct Mixin {
    pub id: Id<Mixin>,
    pub parent_id: Option<i32>,
    pub pos: Option<i32>,
    #[timestamp(created)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
    pub lft: Option<i32>,
    pub rgt: Option<i32>,
    pub root_id: Option<i32>,
    #[column(name = "type")]
    pub type_: Option<String>,
}
crate::ser_model!(Mixin);

/// `Mixin.record_timestamps = false`.
#[model(table_name = "mixins", record_timestamps = false)]
pub struct UnstampedMixin {
    pub id: Id<UnstampedMixin>,
    #[timestamp(none)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
    pub lft: Option<i32>,
}
crate::ser_model!(UnstampedMixin);

// ---- reserved_word_test ---------------------------------------------------------------------------

/// `Select` (`table_name = "select"`): `has_many :groups`.
#[model(table_name = "select")]
#[has_many(groups: RwGroup, foreign_key = select_id)]
pub struct RwSelect {
    pub id: Id<RwSelect>,
}
crate::ser_model!(RwSelect);

/// `Group` (`table_name = "group"`): `belongs_to :select`, `has_one :values`.
#[model(table_name = "group")]
#[belongs_to(select: RwSelect, foreign_key = select_id)]
#[has_one(values_row: RwValues, foreign_key = group_id)]
pub struct RwGroup {
    pub id: Id<RwGroup>,
    #[column(name = "order")]
    pub order_: Option<String>,
    pub select_id: Option<Id<RwSelect>>,
}
crate::ser_model!(RwGroup);

/// `Values` (`table_name = "values"`, `primary_key: :as`).
#[model(table_name = "values")]
pub struct RwValues {
    #[primary_key]
    #[column(name = "as")]
    pub as_: i64,
    pub group_id: Option<i64>,
}
crate::ser_model!(RwValues);

/// `Distinct` (`table_name = "distinct"`): `has_and_belongs_to_many :selects`.
#[model(table_name = "distinct")]
#[has_and_belongs_to_many(selects: RwSelect, join_table = "distinct_select", foreign_key = "distinct_id", association_foreign_key = "select_id")]
pub struct RwDistinct {
    pub id: Id<RwDistinct>,
}
crate::ser_model!(RwDistinct);

// ---- modules_test ---------------------------------------------------------------------------------

/// The class names `MyApplication::Business::{Firm, Client}` store (`store_full_sti_class = false`).
#[db_enum]
pub enum ModKind {
    #[stored("Firm")]
    Firm,
    #[stored("Client")]
    Client,
}

/// A record named the way Rails' `assert_kind_of` records it: the module it lives in and the
/// class its `type` column stores.
pub struct InModule(pub &'static str, pub String);

impl crate::ser::Ser for InModule {
    fn ser(&self) -> Value {
        json!({ "__class": format!("{}::{}", self.0, self.1) })
    }
}

/// `MyApplication::Business::Firm < Company`: `has_many :clients`, `has_one :account`.
#[model(table_name = "companies", sti(column = type_, kinds = [ModKind::Firm]))]
#[has_many(clients: ModClient, foreign_key = firm_id, scope = |q| q.order(ModClient::id))]
#[has_one(account: ModAccount, foreign_key = firm_id, dependent = delete)]
pub struct ModFirm {
    pub id: Id<ModFirm>,
    #[column(name = "type")]
    pub type_: ModKind,
    pub firm_id: Option<i64>,
    pub firm_name: Option<String>,
    pub name: Option<String>,
    pub client_of: Option<i64>,
    #[column(default)]
    pub rating: Option<i64>,
    pub account_id: Option<i32>,
    #[column(default)]
    pub description: Option<String>,
    #[column(default)]
    pub status: Option<i32>,
}
crate::ser_model!(ModFirm);

/// `MyApplication::Business::Client < Company`: `belongs_to :firm, foreign_key: "client_of"`.
#[model(table_name = "companies", sti(column = type_, kinds = [ModKind::Client]))]
#[belongs_to(firm: ModFirm, foreign_key = client_of)]
pub struct ModClient {
    pub id: Id<ModClient>,
    #[column(name = "type")]
    pub type_: ModKind,
    pub firm_id: Option<i64>,
    pub firm_name: Option<String>,
    pub name: Option<String>,
    pub client_of: Option<Id<ModFirm>>,
    #[column(default)]
    pub rating: Option<i64>,
    pub account_id: Option<i32>,
    #[column(default)]
    pub description: Option<String>,
    #[column(default)]
    pub status: Option<i32>,
}

/// `companies.status` is a plain integer in this model (the enum is not declared on `Client`).
impl crate::ser::Ser for ModClient {
    fn ser(&self) -> Value {
        let mut v = crate::ser::record(self);
        v["attributes"]["status"] = json!(self.status);
        v
    }
}

/// `MyApplication::Business::Client::Contact`: the `company_contacts` table Rails infers.
#[model(table_name = "company_contacts")]
pub struct ModContact {
    pub id: Id<ModContact>,
}

/// `MyApplication::Billing::Account`: `belongs_to :firm, class_name: "MyApplication::Business::Firm"`.
#[model(table_name = "accounts")]
#[belongs_to(firm: ModFirm, foreign_key = firm_id)]
pub struct ModAccount {
    pub id: Id<ModAccount>,
    pub firm_id: Option<Id<ModFirm>>,
    pub firm_name: Option<String>,
    pub credit_limit: Option<i32>,
}
crate::ser_model!(ModAccount);

/// `MyApplication::Business::Developer`: `has_and_belongs_to_many :projects`.
#[model(table_name = "developers")]
#[has_and_belongs_to_many(projects: ModProject, join_table = "developers_projects", foreign_key = "developer_id", association_foreign_key = "project_id")]
pub struct ModDeveloper {
    pub id: Id<ModDeveloper>,
    pub name: Option<String>,
}
crate::ser_model!(ModDeveloper);

/// `MyApplication::Business::Project`: `has_and_belongs_to_many :developers`.
#[model(table_name = "projects")]
#[has_and_belongs_to_many(developers: ModDeveloper, join_table = "developers_projects", foreign_key = "project_id", association_foreign_key = "developer_id")]
pub struct ModProject {
    pub id: Id<ModProject>,
    pub name: Option<String>,
}
crate::ser_model!(ModProject);

/// `Shop::Collection`: `has_many :products, dependent: :nullify`.
#[model(table_name = "collections")]
#[has_many(products: ShopProduct, foreign_key = collection_id, dependent = nullify)]
pub struct ShopCollection {
    pub id: Id<ShopCollection>,
    pub name: Option<String>,
}
crate::ser_model!(ShopCollection);

/// `Shop::Product`: `has_many :variants, dependent: :delete_all`.
#[model(table_name = "products")]
#[has_many(variants: ShopVariant, foreign_key = product_id, dependent = delete_all)]
pub struct ShopProduct {
    pub id: Id<ShopProduct>,
    pub collection_id: Option<i64>,
    pub type_id: Option<i64>,
    pub name: Option<String>,
}

/// `price` and `discounted_price` are `numeric` columns without a scale (no model type); Rails'
/// record shows them, NULL on every fixture row.
impl crate::ser::Ser for ShopProduct {
    fn ser(&self) -> Value {
        let mut v = crate::ser::record(self);
        v["attributes"]["price"] = Value::Null;
        v["attributes"]["discounted_price"] = Value::Null;
        v
    }
}

/// `Shop::Variant`.
#[model(table_name = "variants")]
pub struct ShopVariant {
    pub id: Id<ShopVariant>,
    pub product_id: Option<i64>,
    pub name: Option<String>,
}
crate::ser_model!(ShopVariant);
