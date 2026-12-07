//! Unit JS (D214): aliases and models for `eager_load_as` over a table the query reads twice,
//! and for relation scopes that join.
#![allow(missing_docs)]

use loco_orm::prelude::*;

use crate::ar::hm::HmTopic;

/// `Citation` (`citation.rb`): `has_many :citations`, the rows whose `citation_id` is this one.
#[model(table = "citations")]
#[has_many(citations: JsCitation, foreign_key = citation_id)]
pub struct JsCitation {
    pub id: Id<JsCitation>,
    pub book1_id: Option<i64>,
    pub book2_id: Option<i64>,
    pub citation_id: Option<Id<JsCitation>>,
}
crate::ser_model!(JsCitation);

loco_orm::alias!(
    /// Rails' `citations_citations`.
    pub CitationsCitations = JsCitation as "citations_citations"
);
loco_orm::alias!(
    /// Rails' `replies_topics`.
    pub RepliesTopics = HmTopic as "replies_topics"
);

/// `Post` (`posts`) with `has_many :comments` and the skimmers-or-not readers (`post.rb`).
#[model(table = "posts")]
#[has_many(comments: crate::ar::assoc::k1::Comment, foreign_key = post_id)]
#[has_many(lazy_readers_skimmers_or_not: crate::ar::assoc::t4::LazyReader, foreign_key = post_id,
    scope = |q| q.rewhere(crate::ar::assoc::t4::LazyReader::skimmer.in_list([true, false])))]
pub struct JsPost {
    pub id: Id<JsPost>,
    pub author_id: Option<Id<JsAuthor>>,
    pub title: String,
    pub body: String,
}
crate::ser_model!(JsPost);

/// `Author` (`author.rb`): `posts_with_no_comments_2` joins the comments in its scope
/// (`-> { left_joins(:comments).where("comments.id": nil) }`; `posts_with_no_comments` reads the same
/// rows through `includes` and `where("comments.id" => nil)`), and the readers through it.
#[model(table = "authors")]
#[has_many(posts: JsPost, foreign_key = author_id)]
#[has_many(posts_with_no_comments_2: JsPost, foreign_key = author_id,
    scope = |q| q.left_join(JsPost::comments).filter(crate::ar::assoc::k1::Comment::id.is_null()))]
#[has_many(lazy_readers_skimmers_or_not_2: crate::ar::assoc::t4::LazyReader,
    through = posts_with_no_comments_2, source = lazy_readers_skimmers_or_not)]
pub struct JsAuthor {
    pub id: Id<JsAuthor>,
    pub name: String,
    pub author_address_id: Option<i64>,
    pub author_address_extra_id: Option<i64>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<i32>,
}
crate::ser_model!(JsAuthor);
