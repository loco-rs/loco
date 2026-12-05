//! Unit L1 (D130): models of the batches, async-load and strict-loading ports.
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `PostWithDefaultScope`: `default_scope { order(:title) }` (`post.rb:279`).
#[model(table = "posts", default_scope = by_title)]
pub struct PostWithDefaultScope {
    pub id: Id<PostWithDefaultScope>,
    pub author_id: Option<i64>,
    pub title: String,
    pub body: String,
}
crate::ser_model!(PostWithDefaultScope);

fn by_title(q: Query<PostWithDefaultScope>) -> Query<PostWithDefaultScope> {
    q.order_by(PostWithDefaultScope::title)
}

/// `SpecialPostWithDefaultScope`: `default_scope { where(id: [1, 5, 6]) }` (`post.rb:310`).
#[model(table = "posts", default_scope = special)]
pub struct SpecialPostWithDefaultScope {
    pub id: Id<SpecialPostWithDefaultScope>,
    pub author_id: Option<i64>,
    pub title: String,
    pub body: String,
}
crate::ser_model!(SpecialPostWithDefaultScope);

fn special(q: Query<SpecialPostWithDefaultScope>) -> Query<SpecialPostWithDefaultScope> {
    q.filter(SpecialPostWithDefaultScope::id.in_list([
        Id::new(1),
        Id::new(5),
        Id::new(6),
    ]))
}

/// `PostWithDestroyCallback`: `before_destroy { throw :abort if id == 1 }` (`post.rb:357`).
#[model(table = "posts", hooks)]
pub struct PostWithDestroyCallback {
    pub id: Id<PostWithDestroyCallback>,
    pub author_id: Option<i64>,
    pub title: String,
    pub body: String,
}
crate::ser_model!(PostWithDestroyCallback);

impl Hooks for PostWithDestroyCallback {
    fn before_delete(&self) -> Result<()> {
        if *self.id.get() == 1 {
            return Err(Error::aborted::<Self>(Op::Delete));
        }
        Ok(())
    }
}

/// `developers` with both legacy update stamps managed, as Rails' `updated_at` /
/// `updated_on` aliases are (`touch_all` writes both).
#[model(table = "developers")]
pub struct StampedDeveloper {
    pub id: Id<StampedDeveloper>,
    pub name: Option<String>,
    #[timestamp(updated)]
    pub legacy_updated_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub legacy_updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(StampedDeveloper);
