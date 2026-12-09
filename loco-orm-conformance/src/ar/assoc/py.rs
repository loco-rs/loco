//! Unit PY models (D530-D534): `Comment#author` (`belongs_to :author, polymorphic: true`) over
//! `Author` and `Company`, for `belongs_to_associations_test.rb` "tracking polymorphic changes".
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `Author` (`author.rb`), as a polymorphic target.
#[model(table = "authors")]
pub struct PyAuthor {
    pub id: Id<PyAuthor>,
    pub name: String,
}
crate::ser_model!(PyAuthor);

/// `Company`, as a polymorphic target (its id equals `authors(:david)`'s).
#[model(table = "companies")]
pub struct PyCompany {
    pub id: Id<PyCompany>,
    pub name: Option<String>,
}
crate::ser_model!(PyCompany);

/// `Comment` with `belongs_to :author, polymorphic: true` (nullable columns).
#[model(table = "comments")]
pub struct PyComment {
    pub id: Id<PyComment>,
    pub post_id: i32,
    pub body: String,
    #[morph_to(PyAuthor = "Author", PyCompany = "Company")]
    pub author: Option<PyCommentAuthor>,
}
crate::ser_model!(PyComment);
