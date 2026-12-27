//! `attribute_methods_test.rb`, `alias_attribute` declared on a base class and read through a
//! subclass (D2621 follow-up). A model is one struct and takes no alias from another; the alias is a
//! second const of the column on the model that is built. So the value read through the alias is
//! checked, and that a subclass inherits it is not.
#![allow(non_upper_case_globals)]
use loco_orm::prelude::*;
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;

use crate::models::AtTopic;

/// `comments` with `alias_attribute :text, :body` (the STI base of the Rails row).
#[model(table_name = "comments")]
pub struct AtAliasComment {
    pub id: Id<AtAliasComment>,
    pub body: String,
}

impl AtAliasComment {
    pub const text: at_alias_comment::body = at_alias_comment::body;
}

#[tokio::test]
async fn attribute_methods__test_alias_attribute_method_on_an_abstract_class_is_available_on_subclasses(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // `subclass.build(id: 123_456)`, then `object.id_value`.
    let object = AtTopic::new().set(AtTopic::id, Id::new(123_456));
    check("L1521", &object.attribute(AtTopic::id_value));
}

#[tokio::test]
async fn attribute_methods__test_alias_attribute_method_on_a_sti_class_is_available_on_subclasses()
{
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // `subsubclass.build(body: "Text")`, then `comment.text`.
    let comment = AtAliasComment::new().set(AtAliasComment::body, "Text");
    check("L1611", &comment.attribute(AtAliasComment::text));
}
