//! Compile-error hints for Rails methods Loco does not have (D1847).
//!
//! `post.save(db)`, `post.update(db)`, `Post::destroy_all(db)`, `query.pluck("title")` and
//! `query.update_all(db)` are not methods here. Without these shims rustc says only "no method named
//! `save` found" and offers nothing. Each shim exists so the call resolves, then fails on a trait bound
//! that nothing implements, and that trait's `on_unimplemented` message says what to write instead.
//! Nothing here can run: the bound is never satisfied.

use std::future::Ready;

use crate::error::Result;
use crate::model::Model;
use crate::query::Query;

macro_rules! no {
    ($name:ident, $message:literal, $note:literal) => {
        #[doc(hidden)]
        #[diagnostic::on_unimplemented(message = $message, label = "no such method", note = $note)]
        pub trait $name {}
    };
}

no!(
    Abstract,
    "`{Self}` is an abstract class and cannot be instantiated.",
    "declare a concrete model that `extends` it (Rails `AbstractCompany.new` raises NotImplementedError)"
);
no!(
    NoSave,
    "a record has no `save`: it is a value, and a change is a statement",
    "write `post.change().title(\"x\").update(db).await?` (Rails `post.title = \"x\"; post.save`); `Post::new().title(\"x\").create(db).await?` makes a new row"
);
no!(
    NoUpdateOnRecord,
    "a record has no `update(db)`: say what changes first",
    "write `post.change().title(\"x\").update(db).await?` (Rails `post.update(title: \"x\")`)"
);
no!(
    NoDestroyAll,
    "`destroy_all` is not a method of the model",
    "write `Post::query().delete_all(db).await?` for one `DELETE` (Rails `Post.delete_all`); `Post::filter(..).delete_all(db)` narrows it"
);
no!(
    NoPluckText,
    "`pluck` takes no column name text here",
    "select typed columns: `Post::query().select(Post::title).all(db).await?` (Rails `Post.pluck(:title)`); `ids(db)` is `pluck(:id)`"
);
no!(
    NoUpdateAll,
    "a query has no `update_all(db)`: say what to set",
    "write `Post::filter(..).change().votes(0).update_all(db).await?` (Rails `Post.where(..).update_all(votes: 0)`): `update_all` is on the changeset, after you say what to set"
);

/// The Rails methods of a record or a model that Loco answers with a message.
#[doc(hidden)]
pub trait RailsMethods: Sized {
    /// Rails `AbstractCompany.new`.
    fn new() -> Ready<Result<()>>
    where
        Self: Abstract,
    {
        unreachable!("Abstract has no implementations")
    }
    /// Rails `post.save`.
    fn save<A>(self, _db: A) -> Ready<Result<()>>
    where
        Self: NoSave,
    {
        unreachable!("NoSave has no implementations")
    }
    /// Rails `post.update(db)` with nothing to change.
    fn update<A>(self, _db: A) -> Ready<Result<()>>
    where
        Self: NoUpdateOnRecord,
    {
        unreachable!("NoUpdateOnRecord has no implementations")
    }
    /// Rails `Post.destroy_all`.
    fn destroy_all<A>(_db: A) -> Ready<Result<()>>
    where
        Self: NoDestroyAll,
    {
        unreachable!("NoDestroyAll has no implementations")
    }
}
impl<M: Model> RailsMethods for M {}

/// The Rails methods of a query that Loco answers with a message.
#[doc(hidden)]
pub trait QueryMethods: Sized {
    /// Rails `pluck(:title)`.
    fn pluck<A>(self, _columns: A) -> Ready<Result<Vec<()>>>
    where
        Self: NoPluckText,
    {
        unreachable!("NoPluckText has no implementations")
    }
    /// Rails `update_all`.
    fn update_all<A>(self, _db: A) -> Ready<Result<()>>
    where
        Self: NoUpdateAll,
    {
        unreachable!("NoUpdateAll has no implementations")
    }
}
impl<M: Model, S, L> QueryMethods for Query<M, S, L> {}
