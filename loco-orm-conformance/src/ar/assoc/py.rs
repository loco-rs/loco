//! Unit PY models (D530-D534): `Comment#author` (`belongs_to :author, polymorphic: true`) over
//! `Author` and `Company`, for `belongs_to_associations_test.rb` "tracking polymorphic changes".
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `Author` (`author.rb`), as a polymorphic target.
#[model(table_name = "authors")]
pub struct PyAuthor {
    pub id: Id<PyAuthor>,
    pub name: String,
}
crate::ser_model!(PyAuthor);

/// `Company`, as a polymorphic target (its id equals `authors(:david)`'s).
#[model(table_name = "companies")]
pub struct PyCompany {
    pub id: Id<PyCompany>,
    pub name: Option<String>,
}
crate::ser_model!(PyCompany);

/// `Comment` with `belongs_to :author, polymorphic: true` (nullable columns).
#[model(table_name = "comments")]
pub struct PyComment {
    pub id: Id<PyComment>,
    pub post_id: i32,
    pub body: String,
    #[polymorphic(PyAuthor = "Author", PyCompany = "Company")]
    pub author: Option<PyCommentAuthor>,
}
crate::ser_model!(PyComment);

/// `Class.new(Type::Value) { def serialize(_) = raise }` (`types_test.rb:8`): a user type that
/// accepts any value and refuses to serialise it, so the value can be held, reassigned and read
/// back, and only the write fails (D531).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
pub struct InvalidForDatabase;

impl loco_orm::types::AttributeType for InvalidForDatabase {
    type Value = String;
    type Db = String;
    fn cast(input: loco_orm::types::AttributeInput) -> loco_orm::Result<Option<String>> {
        Ok(match input {
            loco_orm::types::AttributeInput::Text(text) => Some(text),
            _ => None,
        })
    }
    fn deserialize(db: String) -> String {
        db
    }
    fn serialize(value: &String) -> String {
        value.clone()
    }
    fn try_serialize(_: &String) -> Result<String, String> {
        Err("serialize raised".to_owned())
    }
}

/// `attribute :foo, invalid_type`, over a string column.
#[model(table_name = "overloaded_types")]
pub struct PyInvalid {
    pub id: Id<PyInvalid>,
    pub inferred_string: Option<loco_orm::types::Attr<InvalidForDatabase>>,
}
