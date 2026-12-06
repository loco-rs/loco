//! Unit E3 (D170): models for the eager, `belongs_to` and `has_one` ports.
#![allow(missing_docs)]

use loco_orm::prelude::*;
use std::cell::RefCell;

thread_local! {
    /// `AuthorAddress.destroyed_author_address_ids` (`author_address.rb`).
    static DESTROYED: RefCell<Vec<i64>> = const { RefCell::new(Vec::new()) };
}

/// `AuthorAddress.destroyed_author_address_ids`.
pub fn destroyed_address_ids() -> Vec<i64> {
    DESTROYED.with(|d| d.borrow().clone())
}

/// `AuthorAddress` (`author_address.rb`): `after_destroy` records the id.
#[model(table = "author_addresses", callbacks)]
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
#[model(table = "authors")]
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
