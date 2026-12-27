//! Unit T2: single-table inheritance over `companies` and `vegetables` (D116).
//!
//! A hierarchy is a `#[db_enum]` of its class names (`#[stored("Firm")]`), a base model whose
//! discriminator is `Option<Kind>`, one model per subtype (`sti(column = .., kinds = [own,
//! descendants..])`) and a closed `#[sti_enum]` family. `companies` keeps Rails' `type`
//! column; `vegetables` configures `custom_type` (`Vegetable.inheritance_column`).
//!
//! Rulings: Rails' abstract class and namespaced classes have no counterpart; a subtype's id
//! type is its own (`Id<Firm>`), so a foreign key to a firm is an `Option<i64>` read with
//! `.raw()` where a port compares it.
//! The enum is named `WhichCompany` on purpose: a `#[db_enum]` named like `CompanyKind` sorts into
//! the trait-impl list a trybuild snapshot prints.
#![allow(missing_docs)]

use crate::ser::Ser;
use loco_orm::prelude::*;
use serde_json::{json, Value};

// ---- companies ------------------------------------------------------------------------------

/// The class names stored in `companies.type`.
#[db_enum]
pub enum WhichCompany {
    #[stored("Firm")]
    Firm,
    #[stored("DependentFirm")]
    DependentFirm,
    #[stored("ExclusivelyDependentFirm")]
    ExclusivelyDependentFirm,
    #[stored("Client")]
    Client,
    #[stored("SpecialClient")]
    SpecialClient,
    #[stored("VerySpecialClient")]
    VerySpecialClient,
    /// `Namespaced::Company` under `store_full_sti_class` (D404): the stored name is the full path.
    #[stored("Namespaced::Company")]
    NamespacedCompany,
}

/// `Company`: the base class. `type` is NULL for a plain company.
#[model(table_name = "companies", sti(column = type_))]
pub struct Company {
    pub id: Id<Company>,
    #[column(name = "type")]
    pub type_: Option<WhichCompany>,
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
crate::ser_model!(Company);

/// `Firm < Company`, with `has_many :clients`.
#[model(table_name = "companies", sti(column = type_, kinds = [WhichCompany::Firm]))]
#[has_many(clients: Client, foreign_key = firm_id)]
pub struct Firm {
    pub id: Id<Firm>,
    #[column(name = "type")]
    pub type_: WhichCompany,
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
crate::ser_model!(Firm);

/// `Client < Company` (`VerySpecialClient < SpecialClient < Client` is a descendant), with
/// `belongs_to :firm`.
#[model(
    table_name = "companies",
    sti(
        column = type_,
        kinds = [WhichCompany::Client, WhichCompany::SpecialClient, WhichCompany::VerySpecialClient]
    )
)]
#[belongs_to(firm: Firm, foreign_key = firm_id)]
pub struct Client {
    pub id: Id<Client>,
    #[column(name = "type")]
    pub type_: WhichCompany,
    pub firm_id: Option<Id<Firm>>,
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
crate::ser_model!(Client);

/// `SpecialClient < Client`, with `VerySpecialClient` below it.
#[model(
    table_name = "companies",
    sti(column = type_, kinds = [WhichCompany::SpecialClient, WhichCompany::VerySpecialClient])
)]
pub struct SpecialClient {
    pub id: Id<SpecialClient>,
    #[column(name = "type")]
    pub type_: WhichCompany,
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
crate::ser_model!(SpecialClient);

/// `VerySpecialClient < SpecialClient < Client`.
#[model(table_name = "companies", sti(column = type_, kinds = [WhichCompany::VerySpecialClient]))]
pub struct VerySpecialClient {
    pub id: Id<VerySpecialClient>,
    #[column(name = "type")]
    pub type_: WhichCompany,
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
crate::ser_model!(VerySpecialClient);

/// `DependentFirm < Company`.
#[model(table_name = "companies", sti(column = type_, kinds = [WhichCompany::DependentFirm]))]
pub struct DependentFirm {
    pub id: Id<DependentFirm>,
    #[column(name = "type")]
    pub type_: WhichCompany,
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
crate::ser_model!(DependentFirm);

/// `ExclusivelyDependentFirm < Company`.
#[model(
    table_name = "companies",
    sti(column = type_, kinds = [WhichCompany::ExclusivelyDependentFirm])
)]
pub struct ExclusivelyDependentFirm {
    pub id: Id<ExclusivelyDependentFirm>,
    #[column(name = "type")]
    pub type_: WhichCompany,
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
crate::ser_model!(ExclusivelyDependentFirm);

/// `Namespaced::Company < Company` (D404); the virtual `metadata` is added by the test's `company_record`.
#[model(table_name = "companies", sti(column = type_, kinds = [WhichCompany::NamespacedCompany]))]
pub struct NamespacedCompany {
    pub id: Id<NamespacedCompany>,
    #[column(name = "type")]
    pub type_: WhichCompany,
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
crate::ser_model!(NamespacedCompany);

/// What a `companies` row is, as Rails' `Company.find` answers.
#[sti_enum(base = Company, kind = WhichCompany, column = type_)]
pub enum AnyCompany {
    #[base]
    Company(Company),
    Firm(Firm),
    DependentFirm(DependentFirm),
    ExclusivelyDependentFirm(ExclusivelyDependentFirm),
    Client(Client),
    SpecialClient(SpecialClient),
    VerySpecialClient(VerySpecialClient),
    NamespacedCompany(NamespacedCompany),
}

/// The class of a record, as Rails' `assert_kind_of` records it.
impl Ser for AnyCompany {
    #[allow(
        clippy::option_if_let_else,
        reason = "the explicit match mirrors the Rails branch being ported"
    )]
    fn ser(&self) -> Value {
        json!({ "__class": match self.kind() {
            None => "Company",
            Some(kind) => loco_orm::__private::DbEnum::as_db(&kind),
        } })
    }
}

// ---- vegetables -----------------------------------------------------------------------------

/// The class names stored in `vegetables.custom_type`.
#[db_enum]
pub enum VegetableKind {
    #[stored("Cucumber")]
    Cucumber,
    #[stored("Cabbage")]
    Cabbage,
    #[stored("GreenCabbage")]
    GreenCabbage,
    #[stored("KingCole")]
    KingCole,
    #[stored("RedCabbage")]
    RedCabbage,
}

/// `Vegetable`: `inheritance_column` is `custom_type`.
#[model(table_name = "vegetables", sti(column = custom_type))]
pub struct Vegetable {
    pub id: Id<Vegetable>,
    pub name: Option<String>,
    pub seller_id: Option<i32>,
    pub custom_type: Option<VegetableKind>,
}
crate::ser_model!(Vegetable);

macro_rules! vegetable {
    ($(#[$m:meta])* $name:ident) => {
        $(#[$m])*
        pub struct $name {
            pub id: Id<$name>,
            pub name: Option<String>,
            pub seller_id: Option<i32>,
            pub custom_type: VegetableKind,
        }
        crate::ser_model!($name);
    };
}

vegetable! {
    /// `Cucumber < Vegetable`.
    #[model(table_name = "vegetables", sti(column = custom_type, kinds = [VegetableKind::Cucumber]))]
    Cucumber
}
vegetable! {
    /// `Cabbage < Vegetable`, with `GreenCabbage`, `KingCole` and `RedCabbage` below it.
    #[model(
        table_name = "vegetables",
        sti(column = custom_type, kinds = [
            VegetableKind::Cabbage,
            VegetableKind::GreenCabbage,
            VegetableKind::KingCole,
            VegetableKind::RedCabbage,
        ])
    )]
    Cabbage
}
vegetable! {
    /// `GreenCabbage < Cabbage`.
    #[model(
        table_name = "vegetables",
        sti(column = custom_type, kinds = [VegetableKind::GreenCabbage, VegetableKind::KingCole])
    )]
    GreenCabbage
}
vegetable! {
    /// `KingCole < GreenCabbage`.
    #[model(table_name = "vegetables", sti(column = custom_type, kinds = [VegetableKind::KingCole]))]
    KingCole
}
vegetable! {
    /// `RedCabbage < Cabbage`.
    #[model(table_name = "vegetables", sti(column = custom_type, kinds = [VegetableKind::RedCabbage]))]
    RedCabbage
}

/// What a `vegetables` row is, as Rails' `Vegetable.find` answers.
#[sti_enum(base = Vegetable, kind = VegetableKind, column = custom_type)]
pub enum AnyVegetable {
    #[base]
    Vegetable(Vegetable),
    Cucumber(Cucumber),
    Cabbage(Cabbage),
    GreenCabbage(GreenCabbage),
    KingCole(KingCole),
    RedCabbage(RedCabbage),
}

impl Ser for AnyVegetable {
    #[allow(
        clippy::option_if_let_else,
        reason = "the explicit match mirrors the Rails branch being ported"
    )]
    fn ser(&self) -> Value {
        json!({ "__class": match self.kind() {
            None => "Vegetable",
            Some(kind) => loco_orm::__private::DbEnum::as_db(&kind),
        } })
    }
}
