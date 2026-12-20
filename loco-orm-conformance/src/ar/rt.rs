//! Unit RT (D199): the models the `relations_test` remainder needs that the shared models do
//! not cover.
#![allow(missing_docs)]

use loco_orm::prelude::*;

use super::assoc::Company;
use crate::models::{Author, Post};

/// `BrokenCar < Car` (`car.rb`): `after_save { raise ActiveRecord::Rollback }`. Only the
/// columns of the `cars` insert Rails writes.
#[model(table_name = "cars", callbacks)]
pub struct RtBrokenCar {
    pub id: Id<RtBrokenCar>,
    pub name: Option<String>,
    #[column(default)]
    pub wheels_count: i32,
    pub wheels_owned_at: Option<NaiveDateTime>,
    #[lock_version]
    pub lock_version: i32,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(RtBrokenCar);

impl Callbacks for RtBrokenCar {
    #[allow(
        clippy::unused_async_trait_impl,
        reason = "the trait method is async; the impl must keep the signature"
    )]
    async fn after_write<E: Executor>(&self, op: Op, _db: &E) -> Result<()> {
        if op == Op::Delete {
            Ok(())
        } else {
            Err(Error::RolledBack)
        }
    }
}

/// `Contract` (`contract.rb`): `attribute :metadata, :json` and `before_save :update_metadata`,
/// which stores `{ code: "%08x" % company_id, company_id:, developer_id: }`. The text is the
/// JSON the attribute serialises (keys in the order Rails writes them).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "contracts", callbacks)]
pub struct RtContract {
    pub id: Id<RtContract>,
    pub developer_id: Option<i64>,
    pub company_id: Option<Id<Company>>,
    pub metadata: Option<String>,
}
crate::ser_model!(RtContract);

impl Callbacks for RtContract {
    fn callbacks(chain: &mut loco_orm::write::callbacks::Chain<Self>) {
        chain.before_save(|draft| {
            let company = draft.get(Self::company_id).map(|id| *id.get());
            let developer = draft.get(Self::developer_id);
            let code = company.map(|id| format!("{id:08x}"));
            draft.set(
                Self::metadata,
                serde_json::json!({
                    "code": code,
                    "company_id": company,
                    "developer_id": developer,
                })
                .to_string(),
            );
            Ok(())
        });
    }
}

/// `Comment` with `belongs_to :post` and `belongs_to :author, polymorphic: true` (closed over
/// `Author`).
#[model(table_name = "comments")]
#[belongs_to(post: Post, counter_cache = legacy_comments_count)]
pub struct RtComment {
    pub id: Id<RtComment>,
    pub post_id: Id<Post>,
    pub body: String,
    #[polymorphic(Author)]
    pub author: RtCommentAuthor,
}
crate::ser_model!(RtComment);
