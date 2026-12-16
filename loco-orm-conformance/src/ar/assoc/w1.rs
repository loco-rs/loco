//! Unit W1: the association-writer fixture models (D111). Each struct is its own model over a
//! fixture table, with the relations of the Rails class restricted to what a port writes
//! through. Rulings:
//! - A relation's owner and its foreign keys share one id type, so the Rails classes that
//!   differ only in a `dependent:` option (`Firm`, `DependentFirm`) are separate structs over
//!   `companies` (STI is the base table, R05).
//! - `dependent: :destroy` is `dependent = delete` (each row through its own delete);
//!   `:delete` is `delete_all`; `:nullify` is `nullify`.
#![allow(missing_docs)]

use loco_orm::prelude::*;

// ---- companies: Firm, DependentFirm, Client ---------------------------------------------------

/// `Firm`: `has_one :account, dependent: :destroy`, `has_one :deletable_account, dependent:
/// :delete`, and the three `clients_of_firm` flavours.
#[model(table_name = "companies")]
#[has_one(account: WAccount, foreign_key = firm_id, dependent = delete)]
#[has_one(deletable_account: WAccount, foreign_key = firm_id, dependent = delete_all)]
#[has_many(clients_of_firm: WClient, foreign_key = client_of)]
#[has_many(dependent_clients_of_firm: WClient, foreign_key = client_of, dependent = delete)]
#[has_many(exclusively_dependent_clients_of_firm: WClient, foreign_key = client_of, dependent = delete_all)]
#[has_many(nullifying_clients_of_firm: WClient, foreign_key = client_of, dependent = nullify)]
pub struct WFirm {
    pub id: Id<WFirm>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub name: Option<String>,
}
crate::ser_model!(WFirm);

/// `DependentFirm`: `has_one :account, dependent: :nullify`.
#[model(table_name = "companies")]
#[has_one(account: WAccount, foreign_key = firm_id, dependent = nullify)]
pub struct WDependentFirm {
    pub id: Id<WDependentFirm>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub name: Option<String>,
}
crate::ser_model!(WDependentFirm);

/// A whole `Account` row (compare it through `AsRails`).
#[model(table_name = "accounts")]
pub struct WAccount {
    pub id: Id<WAccount>,
    pub firm_id: Option<i64>,
    pub firm_name: Option<String>,
    pub credit_limit: Option<i32>,
    pub status: Option<String>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(WAccount);

/// `Client`: `belongs_to :firm, foreign_key: "client_of"`.
#[model(table_name = "companies")]
#[belongs_to(firm: WFirm, foreign_key = client_of)]
pub struct WClient {
    pub id: Id<WClient>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub name: Option<String>,
    pub client_of: Option<Id<WFirm>>,
}
crate::ser_model!(WClient);

// ---- posts, readers, people: has_many :through ------------------------------------------------

/// `Post`: `has_many :readers`, `has_many :people, through: :readers`.
#[model(table_name = "posts")]
#[has_many(readers: WReader, foreign_key = post_id)]
#[has_many(people: WPerson, through = readers, source = person)]
#[has_many(people_delete_all: WPerson, through = readers, source = person, dependent = delete_all)]
#[has_many(people_nullify: WPerson, through = readers, source = person, dependent = nullify)]
#[has_many(people_destroy: WPerson, through = readers, source = person, dependent = delete)]
pub struct WPost {
    pub id: Id<WPost>,
    pub title: String,
    pub body: String,
}
crate::ser_model!(WPost);

#[model(table_name = "people")]
#[has_many(readers: WReader, foreign_key = person_id)]
#[has_many(posts: WPost, through = readers, source = post)]
pub struct WPerson {
    pub id: Id<WPerson>,
    pub first_name: String,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(WPerson);

#[model(table_name = "readers")]
#[belongs_to(post: WPost)]
#[belongs_to(person: WPerson)]
pub struct WReader {
    pub id: Id<WReader>,
    pub post_id: Id<WPost>,
    pub person_id: Id<WPerson>,
    #[column(default)]
    pub skimmer: Option<bool>,
}
crate::ser_model!(WReader);
