//! Unit G2 (D188): models of the `batches_test` and `has_one_associations_test` remainders.
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `Post.select("id, title, type")`: a model that reads only those three columns of `posts`.
#[model(table_name = "posts")]
pub struct PostSlice {
    pub id: Id<PostSlice>,
    pub title: String,
    #[column(name = "type")]
    pub type_: Option<String>,
}
crate::ser_model!(PostSlice);

// ---- has_one_associations_test.rb -------------------------------------------------------------

/// `Firm`: `has_one :account_with_select, -> { select(:id, :firm_id) }, class_name: "Account"`.
#[model(table_name = "companies")]
#[has_one(account_with_select: SelAccount, foreign_key = firm_id)]
pub struct SelFirm {
    pub id: Id<SelFirm>,
    pub name: Option<String>,
}
crate::ser_model!(SelFirm);

/// `Account` read through `select(:id, :firm_id)`: a model of the two columns.
#[model(table_name = "accounts")]
pub struct SelAccount {
    pub id: Id<SelAccount>,
    pub firm_id: Option<Id<SelFirm>>,
}
crate::ser_model!(SelAccount);

/// `Developer` (the owner of a `Ship` through `belongs_to :developer, dependent: :destroy`).
#[model(table_name = "developers")]
pub struct Developer {
    pub id: Id<Developer>,
    pub name: Option<String>,
}
crate::ser_model!(Developer);

/// `Pirate`: `has_one :ship` (no `dependent`).
#[model(table_name = "pirates")]
#[has_one(ship: Ship, foreign_key = pirate_id)]
pub struct Pirate {
    pub id: Id<Pirate>,
    pub catchphrase: Option<String>,
    pub parrot_id: Option<i32>,
    pub non_validated_parrot_id: Option<i32>,
    #[timestamp(none)]
    pub created_on: Option<NaiveDateTime>,
    #[timestamp(none)]
    pub updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(Pirate);

/// `Ship`: `validates_presence_of :name`, `belongs_to :pirate`, `belongs_to :developer, dependent: :destroy`.
#[model(table_name = "ships")]
#[belongs_to(pirate: Pirate)]
#[belongs_to(developer: Developer, dependent = delete)]
pub struct Ship {
    pub id: Id<Ship>,
    #[validate(presence)]
    pub name: Option<String>,
    pub pirate_id: Option<Id<Pirate>>,
    pub developer_id: Option<Id<Developer>>,
    pub update_only_pirate_id: Option<i32>,
    #[column(default)]
    pub treasures_count: Option<i32>,
    #[timestamp(none)]
    pub created_at: Option<NaiveDateTime>,
    pub created_on: Option<NaiveDateTime>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
    pub updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(Ship);

/// `User`: `has_one :let_room` / `:rented_room`, each `dependent: :destroy`.
#[model(table_name = "users")]
#[has_one(let_room: Room, foreign_key = landlord_id, dependent = delete)]
#[has_one(rented_room: Room, foreign_key = tenant_id, dependent = delete)]
pub struct User {
    pub id: Id<User>,
    pub token: Option<String>,
    pub auth_token: Option<String>,
    pub password_digest: Option<String>,
    pub recovery_password_digest: Option<String>,
    #[timestamp(none)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(User);

/// `Room`: `belongs_to :landlord` and `:tenant`, each `class_name: "User", dependent: :destroy`.
#[model(table_name = "rooms")]
#[belongs_to(landlord: User, foreign_key = landlord_id, dependent = delete)]
#[belongs_to(tenant: User, foreign_key = tenant_id, dependent = delete)]
pub struct Room {
    pub id: Id<Room>,
    pub user_id: Option<i64>,
    pub owner_id: Option<i64>,
    pub landlord_id: Option<Id<User>>,
    pub tenant_id: Option<Id<User>>,
}
crate::ser_model!(Room);

/// `DrinkDesignerWithPolymorphicTouchChef`: `has_one :chef, as: :employable, touch: true`.
#[model(table_name = "drink_designers")]
#[has_one(chef: TouchChef, as = employable, touch)]
pub struct TouchDesigner {
    pub id: Id<TouchDesigner>,
    pub name: Option<String>,
}
crate::ser_model!(TouchDesigner);

/// `Chef`: `belongs_to :employable, polymorphic: true`.
#[model(table_name = "chefs")]
pub struct TouchChef {
    pub id: Id<TouchChef>,
    #[polymorphic(TouchDesigner = "DrinkDesignerWithPolymorphicTouchChef")]
    pub employable: TouchChefEmployable,
    pub department_id: Option<i32>,
    pub employable_list_type: Option<String>,
    pub employable_list_id: Option<i32>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(TouchChef);

/// `Firm`: `has_one :account` over the `accounts` of `Account` (credit limit required).
#[model(table_name = "companies")]
#[has_one(account: Account, foreign_key = firm_id)]
pub struct G2Firm {
    pub id: Id<G2Firm>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub name: Option<String>,
}
crate::ser_model!(G2Firm);

/// `Account`: `validates_presence_of :credit_limit`, `belongs_to :firm`.
#[model(table_name = "accounts")]
#[belongs_to(firm: G2Firm)]
pub struct Account {
    pub id: Id<Account>,
    pub firm_id: Option<Id<G2Firm>>,
    pub firm_name: Option<String>,
    #[validate(presence)]
    pub credit_limit: Option<i32>,
    pub status: Option<String>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(Account);

// ---- nested join over a has_one whose foreign key is a string column --------------------------

/// `SpecialAuthor`: `has_one :book, class_name: "SpecialBook", foreign_key: "author_id"`.
#[model(table_name = "authors")]
#[has_one(book: SpecialBook, foreign_key = author_id)]
pub struct SpecialAuthor {
    pub id: Id<SpecialAuthor>,
    pub name: String,
    pub author_address_id: Option<i64>,
    pub author_address_extra_id: Option<i64>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<i32>,
}
crate::ser_model!(SpecialAuthor);

/// `SpecialBook`: `has_one :subscription, class_name: "SpecialSubscription", foreign_key: "subscriber_id"`.
#[model(table_name = "books")]
#[has_one(subscription: SpecialSubscription, foreign_key = subscriber_id)]
pub struct SpecialBook {
    pub id: Id<SpecialBook, i32>,
    pub author_id: Option<Id<SpecialAuthor>>,
    #[column(default)]
    pub status: Option<crate::int_enums::BookStatus>,
}
crate::ser_model!(SpecialBook);

/// `SpecialSubscription`: `belongs_to :book`.
#[model(table_name = "subscriptions")]
pub struct SpecialSubscription {
    pub id: Id<SpecialSubscription>,
    pub subscriber_id: Option<Id<SpecialBook, i32>>,
    pub book_id: Option<i32>,
}
crate::ser_model!(SpecialSubscription);
