//! Unit K1: association scopes (D121). The Rails models whose associations carry a scope
//! lambda (`has_many :hello_posts, -> { where(body: "hello") }, class_name: "Post"`), as
//! structs over the fixture tables. Rulings:
//! - A scope lambda is `scope = |q| ..` (`filter`, `order`, `distinct`, and for a read of one
//!   owner `limit`, `offset`, `joins`, `left_joins`); one that takes the owner is
//!   `scope_with = |q, owner| ..`. Both are typed: a column is a constant, never a string.
//! - `includes` / `preload` in a lambda is not declared: loading is explicit (`includes`).
//! - Rails' `where("comments.id" => nil).includes(:comments)` is `left_joins` + `is_null` in the
//!   scope, since that is what makes `includes` read the table.
#![allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#![allow(missing_docs)]

use super::w1::WAccount;
use loco_orm::prelude::*;

/// `Author` (`author.rb`).
#[model(table_name = "authors")]
#[has_many(posts: Post, foreign_key = author_id)]
#[has_many(hello_posts: Post, foreign_key = author_id, scope = |q| q.filter(Post::body.eq("hello")))]
#[has_many(hello_post_comments: Comment, through = hello_posts, source = comments)]
#[has_many(hello_posts_with_hash_conditions: Post, foreign_key = author_id, scope = |q| q.filter(Post::body.eq("hello")))]
#[has_many(hello_post_comments_with_hash_conditions: Comment, through = hello_posts_with_hash_conditions, source = comments)]
#[has_many(posts_sorted_by_id: Post, foreign_key = author_id, scope = |q| q.order(Post::id))]
#[has_many(comments_desc: Comment, through = posts_sorted_by_id, source = comments, scope = |q| q.order(Comment::id.desc()))]
#[has_many(special_comments_desc: SpecialComment, through = posts_sorted_by_id, source = special_comments, scope = |q| q.order(SpecialComment::id.desc()))]
#[has_many(comments: Comment, through = posts, source = comments)]
#[has_many(funky_comments: Comment, through = posts, source = comments)]
#[has_many(comments_with_order_and_conditions: Comment, through = posts, source = comments,
    scope = |q| q.order(Comment::body).filter(Comment::body.like("Thank%")))]
#[has_many(posts_with_no_comments: Post, foreign_key = author_id,
    scope = |q| q.left_joins(Post::comments).filter(Comment::id.is_null()))]
#[has_many(thinking_posts: Post, foreign_key = author_id, dependent = delete_all,
    scope = |q| q.filter(Post::title.eq("So I was thinking")))]
#[has_many(categorizations: Categorization, foreign_key = author_id)]
#[has_many(categories_like_general: Category, through = categorizations, source = category,
    scope = |q| q.filter(Category::name.eq("General")))]
#[has_many(unique_categorized_posts: Post, through = categorizations, source = post, scope = loco_orm::Query::distinct)]
#[has_many(general_categorizations: Categorization, foreign_key = author_id,
    scope = |q| q.joins(Categorization::category).filter(Category::name.eq("General")))]
#[has_many(general_posts: Post, through = general_categorizations, source = post)]
#[has_many(posts_with_signature: Post, foreign_key = author_id,
    scope_with = |q, author| q.filter(Post::title.like(format!("%by {}%", author.name.to_lowercase()))))]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
    pub author_address_id: Option<i64>,
    pub author_address_extra_id: Option<i64>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<i32>,
}
crate::ser_model!(Author);

/// `Post` (`post.rb`).
#[model(table_name = "posts")]
#[belongs_to(author: Author)]
#[has_many(comments: Comment, foreign_key = post_id)]
#[has_many(special_comments: SpecialComment, foreign_key = post_id)]
#[has_many(readers: Reader, foreign_key = post_id)]
#[has_many(taggings: PostTagging, as = taggable)]
#[has_many(misc_tags: OrderedTag, through = taggings, source = tag, scope = |q| q.filter(OrderedTag::name.eq("Misc")))]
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

/// `SpecialComment < Comment` (`type = "SpecialComment"`; the class a `find` of such a row returns).
#[model(table_name = "comments")]
#[belongs_to(post: Post)]
pub struct SpecialComment {
    pub id: Id<SpecialComment>,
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
crate::ser_model!(SpecialComment);

/// `Category` (`category.rb`): `has_and_belongs_to_many :posts_with_authors_sorted_by_author_id,
/// -> { includes(:author).order("authors.id") }, class_name: "Post"` (`includes` plus an order
/// on its table is a `LEFT OUTER JOIN`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "categories")]
#[has_and_belongs_to_many(
    posts_with_authors_sorted_by_author_id: Post,
    join_table = "categories_posts",
    scope = |q| q.left_joins(Post::author).order(Author::id)
)]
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
#[belongs_to(category: Category)]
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

/// `Person` (`person.rb`): `has_many :posts_with_no_comments, -> { where("comments.id" => nil)
/// .includes(:comments) }, through: :readers, source: :post`; `posts_with_comments_sorted_by_comment_id` is
/// `-> { includes(:comments).order("comments.id") }`, through the same readers.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "people")]
#[has_many(readers: Reader, foreign_key = person_id)]
#[has_many(posts_desc: Post, through = readers, source = post, scope = |q| q.order(Post::id.desc()))]
#[has_many(posts_with_no_comments: Post, through = readers, source = post,
    scope = |q| q.left_joins(Post::comments).filter(Comment::id.is_null()))]
#[has_many(posts_with_comments_sorted_by_comment_id: Post, through = readers, source = post,
    scope = |q| q.left_joins(Post::comments).order(Comment::id))]
pub struct Person {
    pub id: Id<Person>,
    pub first_name: String,
    pub primary_contact_id: Option<Id<Person>>,
    #[column(max_len = 1)]
    pub gender: Option<String>,
    pub number1_fan_id: Option<i64>,
    #[column(default)]
    pub lock_version: i32,
    pub comments: Option<String>,
    #[column(default)]
    pub followers_count: Option<i32>,
    #[column(default)]
    pub friends_too_count: Option<i32>,
    pub best_friend_id: Option<i64>,
    pub best_friend_of_id: Option<i64>,
    #[column(default)]
    pub insures: i32,
    pub born_at: Option<NaiveDateTime>,
    #[column(default)]
    pub cars_count: Option<i32>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(Person);

/// `Reader` (`reader.rb`).
#[model(table_name = "readers")]
#[belongs_to(post: Post)]
#[belongs_to(person: Person)]
pub struct Reader {
    pub id: Id<Reader>,
    pub post_id: Id<Post>,
    pub person_id: Id<Person>,
    #[column(default)]
    pub skimmer: Option<bool>,
    pub first_post_id: Option<i32>,
}
crate::ser_model!(Reader);

/// `Owner` (`owner.rb`): `has_many :pets, -> { order "pets.name desc" }`, `has_many :toys,
/// through: :pets`.
#[model(table_name = "owners")]
#[has_many(pets: Pet, foreign_key = owner_id, scope = |q| q.order(Pet::name.desc()))]
#[has_many(toys: Toy, through = pets, source = toys)]
pub struct Owner {
    #[primary_key]
    pub owner_id: Id<Owner>,
    pub name: Option<String>,
}
crate::ser_model!(Owner);

/// `Pet` (`pet.rb`): `has_many :toys`.
#[model(table_name = "pets")]
#[has_many(toys: Toy, foreign_key = pet_id)]
pub struct Pet {
    #[primary_key]
    pub pet_id: Id<Pet>,
    pub name: Option<String>,
    pub owner_id: Option<Id<Owner>>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(Pet);

/// `Toy` (`toy.rb`): `belongs_to :pet`.
#[model(table_name = "toys")]
#[belongs_to(pet: Pet)]
pub struct Toy {
    #[primary_key]
    pub toy_id: Id<Toy>,
    pub name: Option<String>,
    pub pet_id: Option<Id<Pet>>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(Toy);

/// `OrderedTag` (`tag.rb`): `has_many :ordered_taggings, -> { order("taggings.id DESC") }`,
/// `has_many :tagged_posts, through: :ordered_taggings, source: :taggable, source_type: "Post"`.
#[model(table_name = "tags")]
#[has_many(ordered_taggings: PostTagging, foreign_key = tag_id, scope = |q| q.order(PostTagging::id.desc()))]
#[has_many(tagged_posts: Post, through = ordered_taggings, source = taggable, source_type = Post)]
pub struct OrderedTag {
    pub id: Id<OrderedTag>,
    pub name: Option<String>,
    #[column(default)]
    pub taggings_count: Option<i32>,
}
crate::ser_model!(OrderedTag);

/// `Tagging` seen from a `Post`: `belongs_to :taggable, polymorphic: true` closed over `Post`.
#[model(table_name = "taggings")]
#[belongs_to(tag: OrderedTag)]
pub struct PostTagging {
    pub id: Id<PostTagging>,
    pub tag_id: Option<Id<OrderedTag>>,
    pub super_tag_id: Option<i32>,
    #[polymorphic(Post)]
    pub taggable: PostTaggable,
    pub comment: Option<String>,
    #[column(name = "type")]
    pub type_: Option<String>,
}
crate::ser_model!(PostTagging);

/// `ExclusivelyDependentFirm` (`company.rb`): `has_one :account, dependent: :delete` and the three
/// `dependent_*_conditional_clients_of_firm`, each `-> { order("id").where(name: "BigShot Inc.") }`
/// with `dependent: :delete_all` (a string, a sanitized and a hash condition are one typed filter).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "companies")]
#[has_one(account: WAccount, foreign_key = firm_id, dependent = delete)]
#[has_many(limited_clients: Client, foreign_key = client_of, scope = |q| q.order(Client::id).limit(1))]
#[has_many(dependent_conditional_clients_of_firm: Client, foreign_key = client_of, dependent = delete_all,
    scope = |q| q.order(Client::id).filter(Client::name.eq("BigShot Inc.")))]
#[has_many(dependent_sanitized_conditional_clients_of_firm: Client, foreign_key = client_of, dependent = delete_all,
    scope = |q| q.order(Client::id).filter(Client::name.eq("BigShot Inc.")))]
#[has_many(dependent_hash_conditional_clients_of_firm: Client, foreign_key = client_of, dependent = delete_all,
    scope = |q| q.order(Client::id).filter(Client::name.eq("BigShot Inc.")))]
pub struct Firm {
    pub id: Id<Firm>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub name: Option<String>,
}
crate::ser_model!(Firm);

/// `Client` (`company.rb`).
#[model(table_name = "companies")]
#[belongs_to(firm: Firm, foreign_key = client_of)]
pub struct Client {
    pub id: Id<Client>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub name: Option<String>,
    pub client_of: Option<Id<Firm>>,
}
crate::ser_model!(Client);

/// `Member` (`member.rb`): `has_one :favorite_club, -> { where "memberships.favorite = ?", true },
/// through: :membership, source: :club`. The condition is on the `memberships` table, so it is
/// the scope of the link it belongs to: `favorite_membership`.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "members")]
#[has_one(favorite_membership: Membership, foreign_key = member_id, scope = |q| q.filter(Membership::favorite.eq(true)))]
#[has_one(favorite_club: Club, through = favorite_membership, source = club)]
#[has_one(current_membership: Membership, foreign_key = member_id, scope = |q| q.filter(Membership::type_.eq(1)))]
#[has_one(club: Club, through = current_membership, source = club)]
pub struct Member {
    pub id: Id<Member>,
    pub name: Option<String>,
    pub member_type_id: Option<i64>,
    pub admittable_type: Option<String>,
    pub admittable_id: Option<i64>,
}
crate::ser_model!(Member);

/// `Membership` (`membership.rb`).
#[model(table_name = "memberships")]
#[belongs_to(club: Club)]
pub struct Membership {
    pub id: Id<Membership>,
    pub joined_on: Option<NaiveDateTime>,
    pub club_id: Option<Id<Club>>,
    pub member_id: Option<Id<Member>>,
    #[column(default)]
    pub favorite: Option<bool>,
    #[column(name = "type")]
    pub type_: Option<i32>,
    #[timestamp(none)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(Membership);

/// `Club` (`club.rb`).
#[model(table_name = "clubs")]
pub struct Club {
    pub id: Id<Club>,
    pub name: Option<String>,
    pub category_id: Option<i32>,
}
crate::ser_model!(Club);
