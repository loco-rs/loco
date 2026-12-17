//! Compile-error hints for Rails methods Loco does not have (D1847).
//!
//! `post.save(db)`, `post.update(db)` and `query.update_all(db)` are not methods here. Without these shims rustc says only "no method named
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
    NoUpdateAll,
    "a query has no `update_all(db)`: say what to set",
    "write `Post::filter(..).change().votes(0).update_all(db).await?` (Rails `Post.where(..).update_all(votes: 0)`): `update_all` is on the changeset, after you say what to set"
);

no!(
    NoAttribute,
    "a model has no `attribute(..)` declaration: its fields are the struct's",
    "a field is a struct field, so `Model::attribute(..)` adds nothing at run time; to ask whether a column exists write `Model::has_attribute(\"title\")` (Rails `has_attribute?`)"
);

/// The Rails methods of a record or a model that Loco answers with a message.
#[doc(hidden)]
pub trait RailsMethods: Sized {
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
    /// Rails `klass.attribute :name, type`.
    fn attribute<A>(_name: A)
    where
        Self: NoAttribute,
    {
        unreachable!("NoAttribute has no implementations")
    }
}
impl<M: Model> RailsMethods for M {}

/// The Rails methods of a query that Loco answers with a message.
#[doc(hidden)]
pub trait QueryMethods: Sized {
    /// Rails `update_all`.
    fn update_all<A>(self, _db: A) -> Ready<Result<()>>
    where
        Self: NoUpdateAll,
    {
        unreachable!("NoUpdateAll has no implementations")
    }
}
impl<M: Model, S, L> QueryMethods for Query<M, S, L> {}
