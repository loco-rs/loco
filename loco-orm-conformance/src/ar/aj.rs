//! Models of `activejob/destroy_association_async_test.rb`: owners whose dependents are destroyed by a job
//! (`dependent: :destroy_async`).

use loco_orm::prelude::*;

/// `BookDestroyAsync`: `has_many :tags, through: :taggings`, `has_many :essays` and `has_one :content`.
#[model(table_name = "books")]
#[has_many(taggings: AjTagging, as = taggable)]
#[has_many(tags: AjTag, through = taggings, source = tag, dependent = destroy_async)]
#[has_many(essays: AjEssay, foreign_key = book_id, dependent = destroy_async)]
#[has_one(content: AjContent, foreign_key = book_destroy_async_id, dependent = destroy_async)]
pub struct AjBook {
    pub id: Id<AjBook, i32>,
    pub name: Option<String>,
}
crate::ser_model!(AjBook);

/// `BookDestroyAsync` while `destroy_association_async_batch_size` is 1.
#[model(table_name = "books", destroy_async_batch_size = 1)]
#[has_many(taggings: AjTagging, as = taggable)]
#[has_many(tags: AjTag, through = taggings, source = tag, dependent = destroy_async)]
pub struct AjBatchBook {
    pub id: Id<AjBatchBook, i32>,
}
crate::ser_model!(AjBatchBook);

/// `BookDestroyAsyncWithScopedTags`: `has_many :tags, -> { where name: "Der be rum" }`.
#[model(table_name = "books")]
#[has_many(taggings: AjTagging, as = taggable)]
#[has_many(tags: AjTag, through = taggings, source = tag, scope = |q| q.filter(AjTag::name.eq("Der be rum")), dependent = destroy_async)]
pub struct AjScopedBook {
    pub id: Id<AjScopedBook, i32>,
}
crate::ser_model!(AjScopedBook);

/// `Tagging`: `belongs_to :tag`, `belongs_to :taggable, polymorphic: true`.
#[model(table_name = "taggings")]
#[belongs_to(tag: AjTag, foreign_key = tag_id)]
pub struct AjTagging {
    pub id: Id<AjTagging>,
    pub tag_id: Option<Id<AjTag>>,
    #[polymorphic(
        AjBook = "BookDestroyAsync",
        AjBatchBook = "BatchBookDestroyAsync",
        AjScopedBook = "BookDestroyAsyncWithScopedTags",
        AjSoftParent = "DestroyAsyncParentSoftDelete"
    )]
    pub taggable: Option<AjTaggable>,
}
crate::ser_model!(AjTagging);

/// `Tag`.
#[model(table_name = "tags")]
pub struct AjTag {
    pub id: Id<AjTag>,
    pub name: Option<String>,
    #[column(default)]
    pub taggings_count: Option<i32>,
}
crate::ser_model!(AjTag);

/// `Author`.
#[model(table_name = "authors")]
pub struct AjAuthor {
    pub id: Id<AjAuthor>,
    pub name: String,
}
crate::ser_model!(AjAuthor);

/// The class names stored in `essays.type`.
#[db_enum]
pub enum AjEssayKind {
    #[stored("LongEssayDestroyAsync")]
    Long,
    #[stored("ShortEssayDestroyAsync")]
    Short,
}

/// `EssayDestroyAsync`, the STI base of `LongEssayDestroyAsync` and `ShortEssayDestroyAsync`:
/// `belongs_to :book` and `belongs_to :writer, polymorphic: true`.
#[model(table_name = "essays", sti(column = type_))]
#[belongs_to(book: AjBook, foreign_key = book_id, dependent = destroy_async)]
pub struct AjEssay {
    pub id: Id<AjEssay>,
    #[column(name = "type")]
    pub type_: Option<AjEssayKind>,
    pub name: Option<String>,
    pub book_id: Option<Id<AjBook, i32>>,
    #[polymorphic(AjAuthor = "Author", id_text, dependent = destroy_async)]
    pub writer: Option<AjWriter>,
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
#[has_many(dl_keyed_has_many_through: AjHasManyThrough, through = dl_keyed_join, source = dl_keyed_has_many_through, dependent = destroy_async)]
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
#[belongs_to(dl_keyed_has_many_through: AjHasManyThrough, foreign_key = dl_keyed_has_many_through_id)]
pub struct AjJoin {
    #[primary_key]
    #[column(default)]
    pub joins_key: i64,
    pub destroy_async_parent_id: Option<i64>,
    pub dl_keyed_has_many_through_id: Option<i64>,
}
crate::ser_model!(AjJoin);

/// `DlKeyedHasManyThrough`, keyed by `through_key`.
#[model(table_name = "dl_keyed_has_many_throughs")]
pub struct AjHasManyThrough {
    #[primary_key]
    #[column(default)]
    pub through_key: i64,
}
crate::ser_model!(AjHasManyThrough);

/// `DlKeyedBelongsTo`, keyed by `belongs_key`.
#[model(table_name = "dl_keyed_belongs_tos")]
#[belongs_to(destroy_async_parent: AjParent, foreign_key = destroy_async_parent_id, dependent = destroy_async)]
pub struct AjBelongsTo {
    #[primary_key]
    #[column(default)]
    pub belongs_key: i64,
    pub destroy_async_parent_id: Option<i64>,
}
crate::ser_model!(AjBelongsTo);

/// `DestroyAsyncParentSoftDelete`.
#[model(table_name = "destroy_async_parent_soft_deletes")]
#[has_many(taggings: AjTagging, as = taggable)]
#[has_many(tags: AjTag, through = taggings, source = tag, dependent = destroy_async, ensuring_owner_was = AjSoftParent::is_deleted)]
#[has_one(dl_keyed_has_one: AjSoftHasOne, foreign_key = destroy_async_parent_soft_delete_id, dependent = destroy_async, ensuring_owner_was = AjSoftParent::is_deleted)]
pub struct AjSoftParent {
    pub id: Id<AjSoftParent>,
    pub deleted: Option<bool>,
}
crate::ser_model!(AjSoftParent);

impl AjSoftParent {
    /// `deleted?`.
    #[must_use]
    pub fn is_deleted(&self) -> bool {
        self.deleted == Some(true)
    }
}

/// `DlKeyedHasOne`, as the soft-deleted parent has it.
#[model(table_name = "dl_keyed_has_ones")]
pub struct AjSoftHasOne {
    #[primary_key]
    #[column(default)]
    pub has_one_key: i64,
    pub destroy_async_parent_soft_delete_id: Option<Id<AjSoftParent>>,
}
crate::ser_model!(AjSoftHasOne);

/// `DlKeyedBelongsToSoftDelete`.
#[model(table_name = "dl_keyed_belongs_to_soft_deletes")]
#[belongs_to(parent: AjSoftParent, foreign_key = destroy_async_parent_soft_delete_id, dependent = destroy_async, ensuring_owner_was = AjSoftBelongsTo::is_deleted)]
pub struct AjSoftBelongsTo {
    pub id: Id<AjSoftBelongsTo>,
    pub destroy_async_parent_soft_delete_id: Option<Id<AjSoftParent>>,
    pub deleted: Option<bool>,
}
crate::ser_model!(AjSoftBelongsTo);

impl AjSoftBelongsTo {
    /// `deleted?`.
    #[must_use]
    pub fn is_deleted(&self) -> bool {
        self.deleted == Some(true)
    }
}

/// `DestroyAsyncParentSoftDelete` as the target of a `belongs_to`: its `destroy` marks the row.
#[model(table_name = "destroy_async_parent_soft_deletes")]
pub struct AjMarkedParent {
    pub id: Id<AjMarkedParent>,
    #[soft_delete]
    pub deleted_at: Option<Timestamp>,
}
crate::ser_model!(AjMarkedParent);

/// `DlKeyedBelongsToSoftDelete` of that parent.
#[model(table_name = "dl_keyed_belongs_to_soft_deletes")]
#[belongs_to(parent: AjMarkedParent, foreign_key = destroy_async_parent_soft_delete_id, dependent = destroy_async, ensuring_owner_was = AjMarkedBelongsTo::is_deleted)]
pub struct AjMarkedBelongsTo {
    pub id: Id<AjMarkedBelongsTo>,
    pub destroy_async_parent_soft_delete_id: Option<Id<AjMarkedParent>>,
    pub deleted: Option<bool>,
}
crate::ser_model!(AjMarkedBelongsTo);

impl AjMarkedBelongsTo {
    /// `deleted?`.
    #[must_use]
    pub fn is_deleted(&self) -> bool {
        self.deleted == Some(true)
    }
}

/// `Sharded::BlogPostDestroyAsync`.
#[model(table_name = "sharded_blog_posts", primary_key = (blog_id, id))]
#[has_many(blog_post_tags: AjBlogPostTag, foreign_key = (blog_id, blog_post_id))]
#[has_many(tags: AjShardedTag, through = blog_post_tags, source = tag, dependent = destroy_async)]
#[has_many(comments: AjComment, foreign_key = (blog_id, blog_post_id), dependent = destroy_async)]
pub struct AjBlogPost {
    pub blog_id: i32,
    #[column(default)]
    pub id: i64,
}
crate::ser_model!(AjBlogPost);

/// `Sharded::BlogPostTag`.
#[model(table_name = "sharded_blog_posts_tags", primary_key = (blog_id, id))]
#[belongs_to(tag: AjShardedTag, foreign_key = (blog_id, tag_id))]
pub struct AjBlogPostTag {
    pub blog_id: i32,
    #[column(default)]
    pub id: i64,
    pub blog_post_id: Option<i64>,
    pub tag_id: Option<i64>,
}
crate::ser_model!(AjBlogPostTag);

/// `Sharded::Tag`.
#[model(table_name = "sharded_tags", primary_key = (blog_id, id))]
pub struct AjShardedTag {
    pub blog_id: i32,
    #[column(default)]
    pub id: i64,
    pub name: Option<String>,
}
crate::ser_model!(AjShardedTag);

/// `Sharded::CommentDestroyAsync`.
#[model(table_name = "sharded_comments", primary_key = (blog_id, id))]
#[belongs_to(blog_post: AjBlogPost, foreign_key = (blog_id, blog_post_id), dependent = destroy_async)]
pub struct AjComment {
    pub blog_id: i32,
    #[column(default)]
    pub id: i64,
    pub body: Option<String>,
    pub blog_post_id: Option<i64>,
}
crate::ser_model!(AjComment);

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
