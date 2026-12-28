//! Unit J1: the models of `associations/join_model_test.rb`.
//!
//! The family is its own set of structs (a relation in a through chain must target the next
//! link's model, D107) over the fixture tables, with the associations of the Rails models
//! (`author.rb`, `post.rb`, `tag.rb`, `tagging.rb`, `item.rb`, `category.rb`) restricted to what
//! the join-model ports read. Rulings (D112):
//! - `Tagging#taggable` closes over one model per struct: `PostTagging` over `Post`,
//!   `ItemTagging` over `Item`. The five `PostWith*` structs of `find_post_with_dependency`
//!   are each over `posts` with their own morph struct, so the stored `taggable_type` is the
//!   Rails class name the test writes by hand.
//! - A `has_many` `-> { where(..) }` scope is a `scope = |q| ..` filter (D100).
#![allow(missing_docs)]

use loco_orm::prelude::*;

// ---- authors, posts, comments, categories ---------------------------------------------------

/// `AuthorAddress` (`author_address.rb`): `has_one :author`.
#[model(table_name = "author_addresses")]
#[has_one(author: Author, foreign_key = author_address_id)]
pub struct AuthorAddress {
    pub id: Id<AuthorAddress>,
}
crate::ser_model!(AuthorAddress);

/// `Author` (`author.rb`).
#[model(table_name = "authors")]
#[belongs_to(author_address: AuthorAddress)]
#[has_many(posts: Post, foreign_key = author_id)]
#[has_many(categorizations: Categorization, foreign_key = author_id)]
#[has_many(categories: Category, through = categorizations, source = category)]
#[has_many(
    categories_like_general: Category,
    through = categorizations,
    source = category,
    scope = |q| q.filter(Category::name.eq("General"))
)]
#[has_many(categorized_posts: Post, through = categorizations, source = post)]
#[has_many(unique_categorized_posts: Post, through = categorizations, source = post, scope = loco_orm::Query::distinct)]
#[has_many(comments: Comment, through = posts, source = comments)]
#[has_many(
    ordered_uniq_comments: Comment,
    through = posts,
    source = comments,
    scope = |q| q.distinct().order(Comment::id)
)]
#[has_many(
    ordered_uniq_comments_desc: Comment,
    through = posts,
    source = comments,
    scope = |q| q.distinct().order(Comment::id.desc())
)]
#[has_many(nonexistent_comments: Comment, through = posts, source = nonexistent_comments)]
#[has_many(taggings: PostTagging, through = posts, source = taggings)]
#[has_many(taggings_2: PostTagging, through = posts, source = tagging)]
#[has_many(author_favorites: AuthorFavorite, foreign_key = author_id)]
#[has_many(
    favorite_authors: Author,
    through = author_favorites,
    source = favorite_author,
    scope = |q| q.order(Author::name)
)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
    pub author_address_id: Option<Id<AuthorAddress>>,
    pub author_address_extra_id: Option<i64>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<i32>,
}
crate::ser_model!(Author);

/// `AuthorFavorite` (`author_favorite.rb`): `belongs_to :author`, `belongs_to :favorite_author`.
#[model(table_name = "author_favorites")]
#[belongs_to(author: Author)]
#[belongs_to(favorite_author: Author, foreign_key = favorite_author_id)]
pub struct AuthorFavorite {
    pub id: Id<AuthorFavorite>,
    pub author_id: Option<Id<Author>>,
    pub favorite_author_id: Option<Id<Author>>,
}
crate::ser_model!(AuthorFavorite);

/// `Post` (`post.rb`).
#[model(table_name = "posts")]
#[belongs_to(author: Author)]
#[belongs_to(author_with_posts: Author, foreign_key = author_id, scope = |q| q.includes(Author::posts))]
#[belongs_to(author_with_address: Author, foreign_key = author_id, scope = |q| q.includes(Author::author_address))]
#[has_many(comments: Comment, foreign_key = post_id)]
#[has_many(nonexistent_comments: Comment, foreign_key = post_id, scope = |q| q.filter(Comment::id.lt(Id::<Comment>::new(0))))]
#[has_many(categorizations: Categorization, foreign_key = category_id)]
#[has_many(authors: Author, through = categorizations, source = author)]
#[has_many(taggings: PostTagging, as = taggable)]
#[has_many(tags: Tag, through = taggings, source = tag)]
#[has_many(super_tags: Tag, through = taggings, source = super_tag)]
#[has_many(invalid_taggings: PostTagging, as = taggable, scope = |q| q.filter(PostTagging::id.lt(Id::<PostTagging>::new(0))))]
#[has_many(invalid_tags: Tag, through = invalid_taggings, source = tag)]
#[has_one(tagging: PostTagging, as = taggable)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Option<Id<Author>>,
    pub title: String,
    pub body: String,
    #[column(name = "type")]
    pub type_: Option<String>,
    #[column(default)]
    pub legacy_comments_count: Option<i32>,
    #[column(default)]
    pub taggings_with_delete_all_count: Option<i32>,
    #[column(default)]
    pub taggings_with_destroy_count: Option<i32>,
    #[column(default)]
    pub tags_count: Option<i32>,
    #[column(default)]
    pub indestructible_tags_count: Option<i32>,
    #[column(default)]
    pub tags_with_destroy_count: Option<i32>,
    #[column(default)]
    pub tags_with_nullify_count: Option<i32>,
    pub deleted_at: Option<NaiveDateTime>,
}
crate::ser_model!(Post);

/// `Comment` (`comment.rb`).
#[model(table_name = "comments")]
#[belongs_to(post: Post)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
    pub body: String,
    #[column(name = "type")]
    pub type_: Option<String>,
    #[column(default)]
    pub label: Option<i32>,
    #[column(default)]
    pub tags_count: Option<i32>,
    #[column(default)]
    pub children_count: Option<i32>,
    pub parent_id: Option<i32>,
    pub author_type: Option<String>,
    pub author_id: Option<i64>,
    pub resource_id: Option<String>,
    pub resource_type: Option<String>,
    pub origin_id: Option<i32>,
    pub origin_type: Option<String>,
    pub developer_id: Option<i32>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
    pub deleted_at: Option<NaiveDateTime>,
    pub comments: Option<i32>,
    pub company: Option<i32>,
}
crate::ser_model!(Comment);

/// `Category` (`category.rb`).
#[model(table_name = "categories")]
#[has_many(categorizations: Categorization, foreign_key = category_id)]
#[has_many(authors: Author, through = categorizations, source = author)]
pub struct Category {
    pub id: Id<Category>,
    pub name: String,
    #[column(name = "type")]
    pub type_: Option<String>,
    #[column(default)]
    pub categorizations_count: Option<i32>,
}
crate::ser_model!(Category);

/// `Categorization` (`categorization.rb`).
#[model(table_name = "categorizations")]
#[belongs_to(category: Category, counter_cache = categorizations_count)]
#[belongs_to(author: Author)]
#[belongs_to(post: Post)]
pub struct Categorization {
    pub id: Id<Categorization>,
    pub category_id: Option<Id<Category>>,
    pub named_category_name: Option<String>,
    pub post_id: Option<Id<Post>>,
    pub author_id: Option<Id<Author>>,
    pub special: Option<bool>,
}
crate::ser_model!(Categorization);

// ---- tags, taggings -------------------------------------------------------------------------

/// `Tag` (`tag.rb`).
#[model(table_name = "tags")]
#[has_many(taggings: Tagging, foreign_key = tag_id)]
#[has_many(post_taggings: PostTagging, foreign_key = tag_id)]
#[has_many(null_taggings: PostTagging, foreign_key = tag_id, scope = loco_orm::Query::none)]
#[has_many(tagged_posts: Post, through = post_taggings, source = taggable, source_type = Post)]
#[has_many(null_tagged_posts: Post, through = null_taggings, source = taggable, source_type = Post)]
#[has_one(tagging: Tagging, foreign_key = tag_id)]
pub struct Tag {
    pub id: Id<Tag>,
    pub name: Option<String>,
    #[column(default)]
    pub taggings_count: Option<i32>,
}
crate::ser_model!(Tag);

/// `Tagging` (`tagging.rb`) with `taggable` left as the two columns.
#[model(table_name = "taggings")]
#[belongs_to(tag: Tag)]
pub struct Tagging {
    pub id: Id<Tagging>,
    pub tag_id: Option<Id<Tag>>,
    pub super_tag_id: Option<i32>,
    pub taggable_type: Option<String>,
    pub taggable_id: Option<i32>,
    pub comment: Option<String>,
    #[column(name = "type")]
    pub type_: Option<String>,
}
crate::ser_model!(Tagging);

/// `Tagging` seen from a `Post`.
#[model(table_name = "taggings")]
#[belongs_to(tag: Tag)]
#[belongs_to(super_tag: Tag, foreign_key = super_tag_id)]
pub struct PostTagging {
    pub id: Id<PostTagging>,
    pub tag_id: Option<Id<Tag>>,
    pub super_tag_id: Option<Id<Tag>>,
    #[polymorphic(Post)]
    pub taggable: PostTaggable,
    pub comment: Option<String>,
    #[column(name = "type")]
    pub type_: Option<String>,
}
crate::ser_model!(PostTagging);

/// `Item` (`item.rb`): `has_one :tagging, as: :taggable`.
#[model(table_name = "items")]
#[has_one(tagging: ItemTagging, as = taggable)]
pub struct Item {
    pub id: Id<Item>,
    pub name: Option<String>,
}
crate::ser_model!(Item);

/// `Tagging` seen from an `Item`.
#[model(table_name = "taggings")]
pub struct ItemTagging {
    pub id: Id<ItemTagging>,
    pub tag_id: Option<i32>,
    pub super_tag_id: Option<i32>,
    #[polymorphic(Item)]
    pub taggable: ItemTaggable,
    pub comment: Option<String>,
    #[column(name = "type")]
    pub type_: Option<String>,
}
crate::ser_model!(ItemTagging);

/// `Rating` (`rating.rb`), the third target type of `Tagging.taggable` in the fixtures.
#[model(table_name = "ratings")]
pub struct JRating {
    pub id: Id<JRating>,
    pub comment_id: Option<i32>,
    pub value: Option<i32>,
}
crate::ser_model!(JRating);

/// `Tagging` with `taggable` closed over every class the fixtures tag: `Post`, `Item` and
/// `Rating` (`join_model_test.rb:679`, D841).
#[model(table_name = "taggings")]
pub struct AnyTagging {
    pub id: Id<AnyTagging>,
    pub tag_id: Option<i32>,
    pub super_tag_id: Option<i32>,
    #[polymorphic(Post, Item, JRating = "Rating")]
    pub taggable: AnyTaggable,
    pub comment: Option<String>,
    #[column(name = "type")]
    pub type_: Option<String>,
}
crate::ser_model!(AnyTagging);

// ---- find_post_with_dependency (`join_model_test.rb:759`) --------------------------------------

/// `PostWithHasManyDeleteAll`: `has_many :taggings, as: :taggable, dependent: :delete_all`.
#[model(table_name = "posts")]
#[has_many(taggings: DeleteAllTagging, as = taggable, dependent = delete_all)]
pub struct PostWithHasManyDeleteAll {
    pub id: Id<PostWithHasManyDeleteAll>,
}
/// The taggings of a [`PostWithHasManyDeleteAll`].
#[model(table_name = "taggings")]
pub struct DeleteAllTagging {
    pub id: Id<DeleteAllTagging>,
    #[polymorphic(PostWithHasManyDeleteAll)]
    pub taggable: DeleteAllTaggable,
}

/// `PostWithHasManyDestroy`: `has_many :taggings, as: :taggable, dependent: :destroy`.
#[model(table_name = "posts")]
#[has_many(taggings: DestroyTagging, as = taggable, dependent = delete)]
pub struct PostWithHasManyDestroy {
    pub id: Id<PostWithHasManyDestroy>,
}
/// The taggings of a [`PostWithHasManyDestroy`].
#[model(table_name = "taggings")]
pub struct DestroyTagging {
    pub id: Id<DestroyTagging>,
    #[polymorphic(PostWithHasManyDestroy)]
    pub taggable: DestroyTaggable,
}

/// `PostWithHasOneDestroy`: `has_one :tagging, as: :taggable, dependent: :destroy`.
#[model(table_name = "posts")]
#[has_one(tagging: OneDestroyTagging, as = taggable, dependent = delete)]
pub struct PostWithHasOneDestroy {
    pub id: Id<PostWithHasOneDestroy>,
}
/// The tagging of a [`PostWithHasOneDestroy`].
#[model(table_name = "taggings")]
pub struct OneDestroyTagging {
    pub id: Id<OneDestroyTagging>,
    #[polymorphic(PostWithHasOneDestroy)]
    pub taggable: OneDestroyTaggable,
}

// ---- aircraft / engines (pluralize_table_names = false) ------------------------------------

/// `Aircraft` (`aircraft.rb`): `has_many :engines, foreign_key: "car_id"`.
#[model(table_name = "aircraft")]
#[has_many(engines: Engine, foreign_key = car_id)]
pub struct Aircraft {
    pub id: Id<Aircraft>,
    pub name: Option<String>,
    #[column(default)]
    pub wheels_count: i32,
    pub wheels_owned_at: Option<NaiveDateTime>,
    #[column(default)]
    pub manufactured_at: Option<NaiveDateTime>,
}
crate::ser_model!(Aircraft);

/// `Engine` (`engine.rb`), here over the aircraft.
#[model(table_name = "engines")]
pub struct Engine {
    pub id: Id<Engine>,
    pub car_id: Option<Id<Aircraft>>,
}
crate::ser_model!(Engine);
