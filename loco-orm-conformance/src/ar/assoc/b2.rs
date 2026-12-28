//! Unit B2 (D184): models for the `belongs_to_associations_test` remainder.
#![allow(missing_docs)]

use crate::ar::assoc::k1::Toy;
use loco_orm::prelude::*;
use std::cell::RefCell;
use std::collections::HashMap;

thread_local! {
    /// `Topic#after_touch_called` (`topic.rb`), per row id.
    static TOUCHED: RefCell<HashMap<i64, i64>> = RefCell::new(HashMap::new());
}

/// `topic.after_touch_called` of the topic with this id.
#[must_use]
pub fn after_touch_called(id: i64) -> i64 {
    TOUCHED.with(|t| t.borrow().get(&id).copied().unwrap_or(0))
}

/// `Topic` with `after_touch { self.after_touch_called += 1 }`.
#[model(table_name = "topics", callbacks)]
pub struct BTopic {
    pub id: Id<BTopic>,
    pub title: Option<String>,
    #[column(default)]
    pub replies_count: Option<i32>,
    #[timestamp(created)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(BTopic);

impl Callbacks for BTopic {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.after_touch(|t| {
            TOUCHED.with(|m| *m.borrow_mut().entry(*t.id.get()).or_insert(0) += 1);
            Ok(())
        });
    }
}

/// `Reply`: `belongs_to :topic_with_primary_key, class_name: "Topic", primary_key: "title",
/// foreign_key: "parent_title", counter_cache: "replies_count", touch: true`.
#[model(table_name = "topics")]
#[belongs_to(topic_with_primary_key: BTopic, foreign_key = parent_title, primary_key = title, counter_cache = replies_count, touch)]
pub struct BReply {
    pub id: Id<BReply>,
    pub title: Option<String>,
    pub parent_title: Option<String>,
    #[column(name = "type")]
    pub type_: Option<String>,
    #[timestamp(created)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(BReply);

/// `UndestroyableAuthor`: `before_destroy :dont` (`throw :abort`).
#[model(table_name = "authors", callbacks)]
pub struct UndestroyableAuthor {
    pub id: Id<UndestroyableAuthor>,
    pub name: String,
}
crate::ser_model!(UndestroyableAuthor);

impl Callbacks for UndestroyableAuthor {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.before_destroy(|_| Err(Error::aborted::<Self>(Op::Delete)));
    }
}

/// `DestroyableBook`: `belongs_to :author, class_name: "UndestroyableAuthor", dependent: :destroy`.
#[model(table_name = "books")]
#[belongs_to(author: UndestroyableAuthor, dependent = delete)]
pub struct DestroyableBook {
    pub id: Id<DestroyableBook>,
    pub author_id: Option<Id<UndestroyableAuthor>>,
}
crate::ser_model!(DestroyableBook);

/// `EssayDestroy`: `belongs_to :book, dependent: :destroy, class_name: "DestroyableBook"`.
#[model(table_name = "essays")]
#[belongs_to(book: DestroyableBook, foreign_key = book_id, dependent = delete)]
pub struct EssayDestroy {
    pub id: Id<EssayDestroy>,
    pub book_id: Option<Id<DestroyableBook>>,
}
crate::ser_model!(EssayDestroy);

/// `Tag` (`tags`): the target of a tagging's `super_tag`.
#[model(table_name = "tags")]
pub struct BTag {
    pub id: Id<BTag>,
    pub name: Option<String>,
}
crate::ser_model!(BTag);

/// `Tagging`: `belongs_to :super_tag, class_name: "Tag"`.
#[model(table_name = "taggings")]
#[belongs_to(super_tag: BTag, foreign_key = super_tag_id)]
pub struct BTagging {
    pub id: Id<BTagging>,
    pub tag_id: Option<i32>,
    pub super_tag_id: Option<Id<BTag>>,
    pub comment: Option<String>,
}
crate::ser_model!(BTagging);

/// `Computer`: `belongs_to :developer, foreign_key: "developer"` (the column is also the relation's name).
#[model(table_name = "computers")]
#[belongs_to(developer: crate::ar::assoc::h1::Developer, foreign_key = developer_id)]
pub struct BComputer {
    pub id: Id<BComputer>,
    pub system: Option<String>,
    #[column(name = "developer")]
    pub developer_id: Id<crate::ar::assoc::h1::Developer>,
}
crate::ser_model!(BComputer);

/// `Post` (`posts`): the counter of its comments.
#[model(table_name = "posts")]
pub struct BPost {
    pub id: Id<BPost>,
    #[column(default)]
    pub legacy_comments_count: Option<i32>,
}
crate::ser_model!(BPost);

/// `CommentWithAfterCreateUpdate`: `belongs_to :post, counter_cache: true`, `belongs_to :parent,
/// counter_cache: :children_count`. The `after_create { update(body: "bar") }` is the explicit
/// `update` after the `create` (a hook cannot write: GAPS `callback-writes`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "comments")]
#[belongs_to(post: BPost, counter_cache = legacy_comments_count)]
#[belongs_to(parent: BComment, foreign_key = parent_id, counter_cache = children_count)]
pub struct BComment {
    pub id: Id<BComment>,
    pub post_id: Id<BPost>,
    pub body: String,
    #[column(default)]
    pub children_count: Option<i32>,
    pub parent_id: Option<Id<BComment>>,
}
crate::ser_model!(BComment);

/// `Book`: `has_many :citations, inverse_of: :book`.
#[model(table_name = "books")]
#[has_many(citations: BCitation, foreign_key = book1_id, inverse_of = book)]
pub struct BBook {
    pub id: Id<BBook>,
}
crate::ser_model!(BBook);

/// `Citation`: `belongs_to :book, foreign_key: :book1_id, touch: true`.
#[model(table_name = "citations")]
#[belongs_to(book: BBook, foreign_key = book1_id, touch)]
pub struct BCitation {
    pub id: Id<BCitation>,
    pub book1_id: Option<Id<BBook>>,
}
crate::ser_model!(BCitation);

/// `Sponsor` with `belongs_to :sponsorable, polymorphic: true` closed over `Toy` (a custom key).
#[model(table_name = "sponsors")]
pub struct ToySponsor {
    pub id: Id<ToySponsor>,
    #[polymorphic(Toy)]
    pub sponsorable: ToySponsorable,
}
crate::ser_model!(ToySponsor);

/// `DATS::Bulb` (`bulb.rb`) as the deprecated `belongs_to` suite uses it: `deprecated_car` also
/// has `dependent: :destroy`.
#[model(table_name = "bulbs")]
#[belongs_to(car: crate::ar::assoc::z1::Car, touch)]
#[belongs_to(deprecated_car: crate::ar::assoc::z1::Car, foreign_key = car_id, touch, dependent = delete, deprecated)]
pub struct DBulb {
    #[column(name = "ID")]
    pub id: Id<DBulb>,
    pub car_id: Option<Id<crate::ar::assoc::z1::Car>>,
    pub name: Option<String>,
}
crate::ser_model!(DBulb);

/// A `Toy` as Rails records it: its table also has an `integer` column no field reads.
pub struct AsToy<'a>(pub &'a Toy);

impl crate::ser::Ser for AsToy<'_> {
    fn ser(&self) -> serde_json::Value {
        let mut v = crate::ser::record(self.0);
        if let Some(attrs) = v["attributes"].as_object_mut() {
            attrs.insert("integer".into(), serde_json::Value::Null);
        }
        v
    }
}

/// `Comment`: `belongs_to :author, polymorphic: true`, closed over `Author`.
#[model(table_name = "comments")]
pub struct MorphComment {
    pub id: Id<MorphComment>,
    pub post_id: i64,
    pub body: String,
    #[polymorphic(Author, no_from)]
    pub author: MorphCommentAuthor,
}
crate::ser_model!(MorphComment);
// D268: `no_from` + hand-written `From`: the macro's `From<<T as Keyed>::Key>` is rejected (E0119) when the
// morph target is a type of another crate of the conformance chain; the key type is spelled out instead.
impl From<Id<Author>> for MorphCommentAuthor {
    fn from(id: Id<Author>) -> Self {
        Self::Author(id)
    }
}

use crate::ar::assoc::Author;
