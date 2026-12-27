//! Unit E3 (D170): models for the eager, `belongs_to` and `has_one` ports.
#![allow(missing_docs)]

use loco_orm::prelude::*;
use std::cell::RefCell;

thread_local! {
    /// `AuthorAddress.destroyed_author_address_ids` (`author_address.rb`).
    static DESTROYED: RefCell<Vec<i64>> = const { RefCell::new(Vec::new()) };
}

/// `AuthorAddress.destroyed_author_address_ids`.
#[must_use]
pub fn destroyed_address_ids() -> Vec<i64> {
    DESTROYED.with(|d| d.borrow().clone())
}

/// `AuthorAddress` (`author_address.rb`): `after_destroy` records the id.
#[model(table_name = "author_addresses", callbacks)]
pub struct EAddress {
    pub id: Id<EAddress>,
}
crate::ser_model!(EAddress);

impl Callbacks for EAddress {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.after_destroy(|a| {
            DESTROYED.with(|d| d.borrow_mut().push(*a.id.get()));
            Ok(())
        });
    }
}

/// `Author`: `belongs_to :author_address, dependent: :destroy`,
/// `belongs_to :author_address_extra, dependent: :delete, class_name: "AuthorAddress"`.
#[model(table_name = "authors")]
#[belongs_to(author_address: EAddress, dependent = delete)]
#[belongs_to(author_address_extra: EAddress, foreign_key = author_address_extra_id, dependent = delete_all)]
pub struct EAuthor {
    pub id: Id<EAuthor>,
    pub name: String,
    pub author_address_id: Option<Id<EAddress>>,
    pub author_address_extra_id: Option<Id<EAddress>>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<i32>,
}
crate::ser_model!(EAuthor);

thread_local! {
    /// `Account.destroyed_account_ids` (`account.rb`): firm id to the account ids destroyed.
    static DESTROYED_ACCOUNTS: RefCell<Vec<(i64, i64)>> = const { RefCell::new(Vec::new()) };
}

/// `Account.destroyed_account_ids[firm_id]`.
#[must_use]
pub fn destroyed_account_ids(firm: i64) -> Vec<i64> {
    DESTROYED_ACCOUNTS.with(|d| {
        d.borrow()
            .iter()
            .filter(|(f, _)| *f == firm)
            .map(|(_, a)| *a)
            .collect()
    })
}

/// `Account`: `after_destroy` records the id under its firm.
#[model(table_name = "accounts", callbacks)]
pub struct EAccount {
    pub id: Id<EAccount>,
    pub firm_id: Option<i64>,
    pub firm_name: Option<String>,
    pub credit_limit: Option<i32>,
    pub status: Option<String>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(EAccount);

impl Callbacks for EAccount {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.after_destroy(|a| {
            if let Some(firm) = a.firm_id {
                DESTROYED_ACCOUNTS.with(|d| d.borrow_mut().push((firm, *a.id.get())));
            }
            Ok(())
        });
    }
}

/// `Firm`: `has_one :account, dependent: :destroy`.
#[model(table_name = "companies")]
#[has_one(account: EAccount, foreign_key = firm_id, dependent = delete)]
pub struct EFirm {
    pub id: Id<EFirm>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub name: Option<String>,
}
crate::ser_model!(EFirm);

/// `ExclusivelyDependentFirm`: `has_one :account, dependent: :delete`.
#[model(table_name = "companies")]
#[has_one(account: EAccount, foreign_key = firm_id, dependent = delete_all)]
pub struct EExclusiveFirm {
    pub id: Id<EExclusiveFirm>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub name: Option<String>,
}
crate::ser_model!(EExclusiveFirm);

/// `RestrictedWithExceptionFirm`: `has_one :account, dependent: :restrict_with_exception`.
#[model(table_name = "companies")]
#[has_one(account: EAccount, foreign_key = firm_id, dependent = restrict)]
pub struct ERestrictedFirm {
    pub id: Id<ERestrictedFirm>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub name: Option<String>,
}
crate::ser_model!(ERestrictedFirm);

/// A whole `companies` record named by its stored class (`DependentFirm`), as Rails'
/// `assert_equal` records it (the `AsRails` columns, then the class from `type`).
pub struct AsClass<'a, M>(pub &'a M);

impl<M: loco_orm::Model> crate::ser::Ser for AsClass<'_, M> {
    fn ser(&self) -> serde_json::Value {
        let mut v = crate::ser::Ser::ser(&super::AsRails(self.0));
        if let Some(class) = v["attributes"]["type"].as_str().map(str::to_owned) {
            v["__record"] = serde_json::Value::String(class);
        }
        v
    }
}

// ---- `primary_key:` on a relation (D170) ------------------------------------------------------

/// `Client`: `belongs_to :firm_with_primary_key, class_name: "Firm", primary_key: "name",
/// foreign_key: "firm_name"`.
#[model(table_name = "companies")]
#[belongs_to(firm_with_primary_key: crate::ar::assoc::Company, foreign_key = firm_name, primary_key = name)]
#[belongs_to(firm_with_primary_key_symbols: crate::ar::assoc::Company, foreign_key = firm_name, primary_key = name)]
pub struct PkClient {
    pub id: Id<PkClient>,
    #[column(name = "type")]
    pub type_: Option<String>,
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
crate::ser_model!(PkClient);

/// `Firm`: `has_one :account_using_primary_key, primary_key: "firm_id"` and
/// `has_one :account_using_foreign_and_primary_keys, foreign_key: "firm_name", primary_key: "name"`.
#[model(table_name = "companies")]
#[has_one(account: crate::ar::assoc::Account, foreign_key = firm_id)]
#[has_one(account_using_primary_key: crate::ar::assoc::Account, foreign_key = firm_id, primary_key = firm_id)]
#[has_one(account_using_foreign_and_primary_keys: crate::ar::assoc::Account, foreign_key = firm_name, primary_key = name)]
pub struct PkFirm {
    pub id: Id<PkFirm>,
    #[column(name = "type")]
    pub type_: Option<String>,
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
crate::ser_model!(PkFirm);

/// `Author`: `belongs_to :owned_essay, primary_key: :name, class_name: "Essay"`.
#[model(table_name = "authors")]
#[belongs_to(owned_essay: crate::schema::e::Essay, foreign_key = owned_essay_id, primary_key = name)]
pub struct PkAuthor {
    pub id: Id<PkAuthor>,
    pub name: String,
    pub author_address_id: Option<i64>,
    pub author_address_extra_id: Option<i64>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<i32>,
}
crate::ser_model!(PkAuthor);

/// `Reply`: `belongs_to :topic_with_primary_key, class_name: "Topic", primary_key: "title",
/// foreign_key: "parent_title", counter_cache: "replies_count"`.
#[model(table_name = "topics")]
#[belongs_to(topic_with_primary_key: crate::ar::assoc::i2::Topic, foreign_key = parent_title, primary_key = title, counter_cache = replies_count)]
pub struct PkReply {
    pub id: Id<PkReply>,
    pub title: Option<String>,
    pub parent_title: Option<String>,
    #[column(name = "type")]
    pub type_: Option<String>,
}
crate::ser_model!(PkReply);

/// A `Subscriber` as Rails records it: the string key `nick` and the `id` and `update_count`
/// attributes of the table that no field reads.
pub struct AsSubscriber<'a>(pub &'a super::i2::Subscriber);

impl crate::ser::Ser for AsSubscriber<'_> {
    fn ser(&self) -> serde_json::Value {
        let mut v = crate::ser::record(self.0);
        if let Some(attrs) = v["attributes"].as_object_mut() {
            attrs.insert("id".into(), serde_json::Value::Null);
            attrs.insert("update_count".into(), serde_json::json!(0));
        }
        v
    }
}

// ---- `has_one(.., touch)` (D170) --------------------------------------------------------------

/// `Club`: `has_one :membership, touch: true`.
#[model(table_name = "clubs")]
#[has_one(membership: EMembership, foreign_key = club_id, touch)]
pub struct EClub {
    pub id: Id<EClub>,
    pub name: Option<String>,
    pub category_id: Option<i32>,
}
crate::ser_model!(EClub);

/// `Membership` with a managed `updated_at`.
#[model(table_name = "memberships")]
pub struct EMembership {
    pub id: Id<EMembership>,
    pub joined_on: Option<NaiveDateTime>,
    pub club_id: Option<i64>,
    pub member_id: Option<i32>,
    #[column(default)]
    pub favorite: Option<bool>,
    #[column(name = "type")]
    pub type_: Option<i32>,
    #[timestamp(created)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(EMembership);

/// `Comment`: `belongs_to :parent, class_name: "Comment", counter_cache: :children_count`.
#[model(table_name = "comments")]
#[belongs_to(parent: ETreeComment, foreign_key = parent_id, counter_cache = children_count)]
pub struct ETreeComment {
    pub id: Id<ETreeComment>,
    pub post_id: i64,
    pub body: String,
    #[column(default)]
    pub children_count: Option<i32>,
    pub parent_id: Option<Id<ETreeComment>>,
}
crate::ser_model!(ETreeComment);
