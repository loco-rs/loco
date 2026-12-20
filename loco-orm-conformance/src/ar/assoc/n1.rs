//! Unit N1 models (D107): the Rails models of `nested_through_associations_test.rb` and
//! `join_model_test.rb`, each a struct over a fixture table with the associations of the Rails
//! model restricted to what a port reads. Targets that F1 already built (`Tag`, `Category`
//! columns, `Comment`, `Reader`, `Person` columns) are reused through `f1`.
//!
//! Rulings (D107):
//! - A relation named in a `through` chain must have the model of the next link as its target
//!   type, so a chain keeps one family of structs: `Author -> Post -> PostTagging -> Tag` is
//!   all defined here; `Tag`, `Comment`, `Reader` come from F1 and are only ever targets.
//! - A scope lambda that names another table's column (`where(posts: { title: .. })` on a
//!   `Tag` target) is a filter on that table's column; it is valid wherever the relation reads
//!   through the joined table (`related`, `joins`).
//! - `Sponsor` is two structs over `sponsors`: `MemberSponsor` closes the polymorphic
//!   `sponsorable` over `Member` (the fixtures also hold an `Author` row), `Sponsor` has the
//!   plain columns.
#![allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#![allow(missing_docs)]

use super::f1::{Author as F1Author, Comment, Post as F1Post, Reader, Tag};
use loco_orm::prelude::*;

const MISC_TITLES: [&str; 2] = ["misc post by bob", "misc post by mary"];

// ---- authors, posts, taggings -------------------------------------------------------------

/// `Author` (`author.rb`) with the nested `through` relations of the test.
#[model(table_name = "authors")]
#[has_many(posts: Post, foreign_key = author_id)]
#[has_many(books: Book, foreign_key = author_id)]
#[has_many(taggings: PostTagging, through = posts, source = taggings)]
#[has_many(tags: Tag, through = posts, source = tags)]
#[has_many(tagging_tags: Tag, through = taggings, source = tag)]
#[has_many(scoped_tags: Tag, through = posts, source = scoped_tags)]
#[has_many(scoped_tagging_tags: Tag, through = taggings, source = scoped_tag)]
#[has_many(distinct_tags: Tag, through = posts, source = tags, scope = |q| q.distinct().order(Tag::name))]
#[has_many(subscriptions: Subscription, through = books, source = subscriptions)]
#[has_many(subscribers: Subscriber, through = subscriptions, source = subscriber, scope = |q| q.order(Subscriber::nick))]
#[has_many(distinct_subscribers: Subscriber, through = subscriptions, source = subscriber, scope = |q| q.distinct().order(Subscriber::nick))]
#[has_many(misc_posts: Post, foreign_key = author_id, scope = |q| q.filter(Post::title.in_list(MISC_TITLES.map(String::from))))]
#[has_many(misc_post_first_blue_tags: Tag, through = misc_posts, source = first_blue_tags)]
#[has_many(misc_post_first_blue_tags_2: Tag, through = posts, source = first_blue_tags_2, scope_on = |q: Query<Post>| q.filter(Post::title.in_list(MISC_TITLES.map(String::from))))]
#[has_many(essays: Essay, foreign_key = writer_id, primary_key = name)]
#[has_many(essay_categories: Category, through = essays, source = category)]
#[belongs_to(owned_essay: Essay, foreign_key = owned_essay_id, primary_key = name)]
#[has_one(owned_essay_category: Category, through = owned_essay, source = category)]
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

/// `Post` (`post.rb`): `taggings, as: :taggable`, `tags`, `first_taggings`, `first_blue_tags`,
/// `first_blue_tags_2`, `comments`.
#[model(table_name = "posts")]
#[belongs_to(author: Author)]
#[has_many(comments: Comment, foreign_key = post_id)]
#[has_many(special_comments: Comment, foreign_key = post_id, scope = |q| q.filter(Comment::type_.eq("SpecialComment")))]
#[has_many(taggings: PostTagging, as = taggable)]
#[has_many(tags: Tag, through = taggings, source = tag)]
#[has_many(scoped_tags: Tag, through = taggings, source = scoped_tag)]
#[has_many(first_taggings: PostTagging, as = taggable, scope = |q| q.filter(PostTagging::comment.eq("first")))]
#[has_many(first_blue_tags: Tag, through = first_taggings, source = tag, scope = |q| q.filter(Tag::name.eq("Blue")))]
#[has_many(first_blue_tags_2: Tag, through = taggings, source = blue_tag, scope_on = |q: Query<PostTagging>| q.filter(PostTagging::comment.eq("first")))]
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

/// `Tagging` (`tagging.rb`) seen from a `Post`: `belongs_to :taggable, polymorphic: true` closed
/// over `Post`, and `belongs_to :blue_tag, -> { where tags: { name: "Blue" } }`.
///
/// Rails declares `belongs_to :tag, -> { includes(:tagging) }`; two of the nested-through tests
/// clear that scope halfway through. `scoped_tag` is the association as declared and `tag` the
/// one with its scope cleared (the `scoped_*` relations of `Author` and `Post` go through
/// `scoped_tag`).
#[model(table_name = "taggings")]
#[belongs_to(tag: Tag)]
#[belongs_to(scoped_tag: Tag, foreign_key = tag_id, scope = |q| q.includes(Tag::tagging))]
#[belongs_to(blue_tag: Tag, foreign_key = tag_id, scope = |q| q.filter(Tag::name.eq("Blue")))]
pub struct PostTagging {
    pub id: Id<PostTagging>,
    pub tag_id: Option<Id<Tag>>,
    pub super_tag_id: Option<i32>,
    #[polymorphic(Post)]
    pub taggable: PostTaggable,
    pub comment: Option<String>,
    #[column(name = "type")]
    pub type_: Option<String>,
}
crate::ser_model!(PostTagging);

/// `Categorization` (`categorization.rb`): `has_many :post_taggings, through: :author,
/// source: :taggings`.
#[model(table_name = "categorizations")]
#[belongs_to(author: Author)]
#[has_many(post_taggings: PostTagging, through = author, source = taggings)]
pub struct Categorization {
    pub id: Id<Categorization>,
    pub category_id: Option<i64>,
    pub named_category_name: Option<String>,
    pub post_id: Option<i64>,
    pub author_id: Option<Id<Author>>,
    pub special: Option<bool>,
}
crate::ser_model!(Categorization);

/// `Category` (`category.rb`): `has_and_belongs_to_many :posts`, `post_comments`,
/// `ordered_post_comments` (`-> { order(id: :desc) }`).
#[model(table_name = "categories")]
#[has_and_belongs_to_many(posts: Post, join_table = "categories_posts")]
#[has_many(post_comments: Comment, through = posts, source = comments)]
#[has_many(ordered_post_comments: Comment, through = posts, source = comments, scope = |q| q.order(Comment::id.desc()))]
pub struct Category {
    pub id: Id<Category>,
    pub name: String,
    #[column(name = "type")]
    pub type_: Option<String>,
    #[column(default)]
    pub categorizations_count: Option<i32>,
}
crate::ser_model!(Category);

// ---- books, subscriptions ---------------------------------------------------------------------

/// `Book` (`book.rb`): `has_many :subscriptions`. Only the key is declared; no port reads a book.
#[model(table_name = "books")]
#[has_many(subscriptions: Subscription, foreign_key = book_id)]
pub struct Book {
    pub id: Id<Book>,
    pub author_id: Option<i64>,
}

/// `Subscription` (`subscription.rb`): `belongs_to :subscriber`, `belongs_to :book`.
#[model(table_name = "subscriptions")]
#[belongs_to(subscriber: Subscriber)]
#[belongs_to(book: Book)]
pub struct Subscription {
    pub id: Id<Subscription>,
    pub subscriber_id: Option<String>,
    pub book_id: Option<Id<Book>>,
}

/// `Subscriber` (`subscriber.rb`), keyed on the string `nick`.
#[model(table_name = "subscribers")]
pub struct Subscriber {
    #[primary_key]
    pub nick: String,
    pub name: Option<String>,
    #[column(name = "id")]
    pub legacy_id: Option<i32>,
    #[column(default)]
    pub books_count: i32,
    #[column(default)]
    pub update_count: i32,
}
crate::ser_model!(Subscriber);

// ---- members, clubs, organizations -------------------------------------------------------------

/// `Member` (`member.rb`).
#[model(table_name = "members")]
#[belongs_to(member_type: MemberType, foreign_key = member_type_id)]
#[has_one(member_detail: MemberDetail, foreign_key = member_id)]
#[has_one(organization: Organization, through = member_detail, source = organization)]
#[has_one(sponsor: MemberSponsor, as = sponsorable)]
#[has_one(sponsor_club: Club, through = sponsor, source = sponsor_club)]
#[has_many(nested_member_types: MemberType, through = member_detail, source = member_type)]
#[has_one(nested_member_type: MemberType, through = member_detail, source = member_type)]
#[has_many(nested_sponsors: Sponsor, through = sponsor_club, source = sponsor)]
#[has_many(organization_member_details: MemberDetail, through = member_detail, source = organization_member_details)]
#[has_many(organization_member_details_2: MemberDetail, through = organization, source = member_details)]
pub struct Member {
    pub id: Id<Member>,
    pub name: Option<String>,
    pub member_type_id: Option<Id<MemberType>>,
    pub admittable_type: Option<String>,
    pub admittable_id: Option<i64>,
}
crate::ser_model!(Member);

/// `MemberType` (`member_type.rb`).
#[model(table_name = "member_types")]
pub struct MemberType {
    pub id: Id<MemberType>,
    pub name: Option<String>,
}
crate::ser_model!(MemberType);

/// `MemberDetail` (`member_detail.rb`): `belongs_to :member`, `:organization`, `has_one
/// :member_type, through: :member`, `has_many :organization_member_details, through:
/// :organization, source: :member_details`.
#[model(table_name = "member_details")]
#[belongs_to(member: Member)]
#[belongs_to(organization: Organization)]
#[has_one(member_type: MemberType, through = member, source = member_type)]
#[has_many(organization_member_details: MemberDetail, through = organization, source = member_details)]
pub struct MemberDetail {
    pub id: Id<MemberDetail>,
    pub member_id: Option<Id<Member>>,
    pub organization_id: Option<Id<Organization>>,
    pub extra_data: Option<String>,
}
crate::ser_model!(MemberDetail);

/// `Essay` (`essay.rb`): `belongs_to :category, primary_key: :name`.
#[model(table_name = "essays")]
#[belongs_to(category: Category, foreign_key = category_id, primary_key = name)]
pub struct Essay {
    pub id: Id<Essay>,
    pub name: Option<String>,
    pub category_id: Option<String>,
    pub writer_id: Option<String>,
}
crate::ser_model!(Essay);

/// `Organization` (`organization.rb`): `has_many :member_details`, `:authors` and `:author` over
/// `name`, and the throughs that end in `Category`.
#[model(table_name = "organizations")]
#[has_many(member_details: MemberDetail, foreign_key = organization_id)]
#[has_many(authors: Author, foreign_key = organization_id, primary_key = name)]
#[has_one(author: Author, foreign_key = organization_id, primary_key = name)]
#[has_many(author_essay_categories: Category, through = authors, source = essay_categories)]
#[has_one(author_owned_essay_category: Category, through = author, source = owned_essay_category)]
pub struct Organization {
    pub id: Id<Organization>,
    pub name: Option<String>,
}
crate::ser_model!(Organization);

/// `Sponsor` (`sponsor.rb`) with `sponsorable` closed over `Member`.
#[model(table_name = "sponsors")]
#[belongs_to(sponsor_club: Club, foreign_key = club_id)]
pub struct MemberSponsor {
    pub id: Id<MemberSponsor>,
    pub club_id: Option<Id<Club>>,
    #[polymorphic(Member)]
    pub sponsorable: SponsorSponsorable,
    pub sponsor_type: Option<String>,
    pub sponsor_id: Option<i64>,
}
crate::ser_model!(MemberSponsor);

/// `Sponsor` with the plain columns.
#[model(table_name = "sponsors")]
#[belongs_to(sponsor_club: Club, foreign_key = club_id)]
pub struct Sponsor {
    pub id: Id<Sponsor>,
    pub club_id: Option<Id<Club>>,
    pub sponsorable_type: Option<String>,
    pub sponsorable_id: Option<i64>,
    pub sponsor_type: Option<String>,
    pub sponsor_id: Option<i64>,
}
crate::ser_model!(Sponsor);

/// `Club` (`club.rb`): `has_one :sponsor`.
#[model(table_name = "clubs")]
#[has_one(sponsor: Sponsor, foreign_key = club_id)]
pub struct Club {
    pub id: Id<Club>,
    pub name: Option<String>,
    pub category_id: Option<i32>,
}
crate::ser_model!(Club);

// ---- people, references, jobs --------------------------------------------------------------------

/// `Person` (`person.rb`): `agents, class_name: "Person", foreign_key: "primary_contact_id"`,
/// `posts through readers`, `agents_posts through agents`, `agents_posts_authors`.
#[model(table_name = "people")]
#[has_many(readers: Reader, foreign_key = person_id)]
#[has_many(posts: F1Post, through = readers, source = post)]
#[has_many(agents: Person, foreign_key = primary_contact_id)]
#[has_many(agents_posts: F1Post, through = agents, source = posts)]
#[has_many(agents_posts_authors: F1Author, through = agents_posts, source = author)]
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

/// `Reference` (`reference.rb`): `belongs_to :person`, `has_many :agents_posts_authors,
/// through: :person`.
#[model(table_name = "references")]
#[belongs_to(person: Person)]
#[has_many(agents_posts_authors: F1Author, through = person, source = agents_posts_authors)]
pub struct Reference {
    pub id: Id<Reference>,
    pub person_id: Option<Id<Person>>,
    pub job_id: Option<Id<Job>>,
    pub favorite: Option<bool>,
    #[column(default)]
    pub lock_version: Option<i32>,
}
crate::ser_model!(Reference);

/// `Job` (`job.rb`): `has_many :references`, `:people through references`, `:agents through
/// people`.
#[model(table_name = "jobs")]
#[has_many(references: Reference, foreign_key = job_id)]
#[has_many(people: Person, through = references, source = person)]
#[has_many(agents: Person, through = people, source = agents)]
pub struct Job {
    pub id: Id<Job>,
    pub ideal_reference_id: Option<i32>,
}
crate::ser_model!(Job);

// ---- hotels ----------------------------------------------------------------------------------------

/// `Hotel` (`hotel.rb`): `departments`, `chefs through departments`, `cake_designers` and
/// `drink_designers` through `chefs` over the polymorphic `employable`.
#[model(table_name = "hotels")]
#[has_many(departments: Department, foreign_key = hotel_id)]
#[has_many(chefs: Chef, through = departments, source = chefs)]
#[has_many(cake_designers: CakeDesigner, through = chefs, source = employable, source_type = CakeDesigner)]
#[has_many(drink_designers: DrinkDesigner, through = chefs, source = employable, source_type = DrinkDesigner)]
#[has_many(recipes: Recipe, through = chefs, source = recipes)]
pub struct Hotel {
    pub id: Id<Hotel>,
}
crate::ser_model!(Hotel);

/// `Department` (`department.rb`).
#[model(table_name = "departments")]
#[has_many(chefs: Chef, foreign_key = department_id)]
pub struct Department {
    pub id: Id<Department>,
    pub hotel_id: Option<Id<Hotel>>,
}
crate::ser_model!(Department);

/// `Chef` (`chef.rb`): `belongs_to :employable, polymorphic: true`, `has_many :recipes`.
#[model(table_name = "chefs")]
#[has_many(recipes: Recipe, foreign_key = chef_id)]
pub struct Chef {
    pub id: Id<Chef>,
    #[polymorphic(CakeDesigner, DrinkDesigner)]
    pub employable: Employable,
    pub department_id: Option<Id<Department>>,
    pub employable_list_type: Option<String>,
    pub employable_list_id: Option<i32>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(Chef);

/// `Recipe` (`recipe.rb`): `belongs_to :chef`, `belongs_to :hotel`.
#[model(table_name = "recipes")]
pub struct Recipe {
    pub id: Id<Recipe>,
    pub chef_id: Option<Id<Chef>>,
    pub hotel_id: Option<Id<Hotel>>,
}
crate::ser_model!(Recipe);

/// `CakeDesigner` (`cake_designer.rb`): `has_one :chef, as: :employable`.
#[model(table_name = "cake_designers")]
#[has_one(chef: Chef, as = employable)]
pub struct CakeDesigner {
    pub id: Id<CakeDesigner>,
}
crate::ser_model!(CakeDesigner);

/// `DrinkDesigner` (`drink_designer.rb`): `has_one :chef, as: :employable`.
#[model(table_name = "drink_designers")]
#[has_one(chef: Chef, as = employable)]
pub struct DrinkDesigner {
    pub id: Id<DrinkDesigner>,
    pub name: Option<String>,
}
crate::ser_model!(DrinkDesigner);
