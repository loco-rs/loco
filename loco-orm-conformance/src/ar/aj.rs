//! Models of `activejob/destroy_association_async_test.rb`: owners whose dependents are destroyed by a job
//! (`dependent: :destroy_async`). The associations loco-orm cannot declare that way (a `belongs_to`, a
//! `through`) are left out; their rows are counted as failing.

use loco_orm::prelude::*;

/// `BookDestroyAsync`: `has_many :essays` and `has_one :content`.
#[model(table_name = "books")]
#[has_many(essays: AjEssay, foreign_key = book_id, dependent = destroy_async)]
#[has_one(content: AjContent, foreign_key = book_destroy_async_id, dependent = destroy_async)]
pub struct AjBook {
    pub id: Id<AjBook, i32>,
    pub name: Option<String>,
}
crate::ser_model!(AjBook);

/// The class names stored in `essays.type`.
#[db_enum]
pub enum AjEssayKind {
    #[stored("LongEssayDestroyAsync")]
    Long,
    #[stored("ShortEssayDestroyAsync")]
    Short,
}

/// `EssayDestroyAsync`, the STI base of `LongEssayDestroyAsync` and `ShortEssayDestroyAsync`.
#[model(table_name = "essays", sti(column = type_))]
pub struct AjEssay {
    pub id: Id<AjEssay>,
    #[column(name = "type")]
    pub type_: Option<AjEssayKind>,
    pub name: Option<String>,
    pub book_id: Option<i64>,
}
crate::ser_model!(AjEssay);

/// `LongEssayDestroyAsync < EssayDestroyAsync`.
#[model(table_name = "essays", sti(column = type_, kinds = [AjEssayKind::Long], within = [AjEssay]))]
pub struct AjLongEssay {
    pub id: Id<AjLongEssay>,
    #[column(name = "type")]
    pub type_: AjEssayKind,
    pub book_id: Option<i64>,
}
crate::ser_model!(AjLongEssay);

/// `ShortEssayDestroyAsync < EssayDestroyAsync`.
#[model(table_name = "essays", sti(column = type_, kinds = [AjEssayKind::Short], within = [AjEssay]))]
pub struct AjShortEssay {
    pub id: Id<AjShortEssay>,
    #[column(name = "type")]
    pub type_: AjEssayKind,
    pub book_id: Option<i64>,
}
crate::ser_model!(AjShortEssay);

/// `Content`.
#[model(table_name = "content")]
pub struct AjContent {
    pub id: Id<AjContent>,
    pub title: Option<String>,
    pub book_destroy_async_id: Option<i64>,
}
crate::ser_model!(AjContent);

/// `DestroyAsyncParent`, keyed by `parent_id`.
#[model(table_name = "destroy_async_parents")]
#[has_one(dl_keyed_has_one: AjHasOne, foreign_key = destroy_async_parent_id, dependent = destroy_async)]
#[has_many(dl_keyed_has_many: AjHasMany, foreign_key = many_key, dependent = destroy_async)]
#[has_many(dl_keyed_join: AjJoin, foreign_key = destroy_async_parent_id, dependent = destroy_async)]
pub struct AjParent {
    #[primary_key]
    #[column(default)]
    pub parent_id: i64,
    pub name: Option<String>,
}
crate::ser_model!(AjParent);

/// `DlKeyedHasOne`, keyed by `has_one_key`.
#[model(table_name = "dl_keyed_has_ones")]
pub struct AjHasOne {
    #[primary_key]
    #[column(default)]
    pub has_one_key: i64,
    pub destroy_async_parent_id: Option<i64>,
}
crate::ser_model!(AjHasOne);

/// `DlKeyedHasMany`: its own key is the foreign key too.
#[model(table_name = "dl_keyed_has_manies")]
pub struct AjHasMany {
    #[primary_key]
    pub many_key: i64,
    pub destroy_async_parent_id: Option<i64>,
}
crate::ser_model!(AjHasMany);

/// `DlKeyedJoin`, keyed by `joins_key`.
#[model(table_name = "dl_keyed_joins")]
pub struct AjJoin {
    #[primary_key]
    #[column(default)]
    pub joins_key: i64,
    pub destroy_async_parent_id: Option<i64>,
    pub dl_keyed_has_many_through_id: Option<i64>,
}
crate::ser_model!(AjJoin);

/// `Cpk::BookDestroyAsync`.
#[model(table_name = "cpk_books", primary_key = (author_id, id))]
#[has_many(chapters: AjChapter, foreign_key = (author_id, book_id), dependent = destroy_async)]
pub struct AjCpkBook {
    pub author_id: i32,
    pub id: i32,
    pub title: Option<String>,
    pub revision: Option<i32>,
    pub order_id: Option<i32>,
    pub shop_id: Option<i32>,
}
crate::ser_model!(AjCpkBook);

/// `Cpk::ChapterDestroyAsync`.
#[model(table_name = "cpk_chapters", primary_key = (author_id, id))]
pub struct AjChapter {
    pub author_id: i32,
    pub id: i32,
    pub book_id: Option<i32>,
    pub title: Option<String>,
}
crate::ser_model!(AjChapter);
