//! Unit BE (D395): the models of `add_cancelling_before_{destroy,save}_with_db_side_effect_to_topic`
//! (`transactions_test.rb`): a `before_*` callback that runs `Book.create` and then
//! `throw :abort`. The hook gets the executor of the write (`Callbacks::before_write_in`,
//! `before_delete_in`), so the `Book` it creates is part of the write's transaction.
#![allow(missing_docs)]

use loco_orm::prelude::*;

use crate::schema::b::Book;

/// `Topic` with `before_save { Book.create; throw :abort }`.
#[model(table = "topics", callbacks)]
pub struct BeSaveTopic {
    pub id: Id<BeSaveTopic>,
    pub title: Option<String>,
    pub author_name: Option<String>,
}

impl Callbacks for BeSaveTopic {
    async fn before_write_in<E: loco_orm::Primary>(
        _draft: &mut Draft<'_, Self>,
        op: Op,
        db: &E,
    ) -> Result<()> {
        Book::new().create(db).await?;
        Err(Error::aborted::<Self>(op))
    }
}

/// `Topic` with `before_destroy { Book.create; throw :abort }`.
#[model(table = "topics", callbacks)]
pub struct BeDestroyTopic {
    pub id: Id<BeDestroyTopic>,
    pub title: Option<String>,
    pub author_name: Option<String>,
}

impl Callbacks for BeDestroyTopic {
    async fn before_delete_in<E: loco_orm::Primary>(&self, db: &E) -> Result<()> {
        Book::new().create(db).await?;
        Err(Error::aborted::<Self>(Op::Delete))
    }
}
