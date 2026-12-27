//! Unit NQ (D264): models of the association reads that Rails guarantees in memory.
#![allow(missing_docs)]

use super::super::js::JsSpecialProject;
use loco_orm::prelude::*;

/// `Developer#sym_special_projects` (`developer.rb`): `has_and_belongs_to_many
/// :sym_special_projects, join_table: :developers_projects, class_name: "SpecialProject"`.
#[model(table_name = "developers")]
#[has_and_belongs_to_many(
    sym_special_projects: JsSpecialProject,
    join_table = "developers_projects",
    foreign_key = "developer_id",
    association_foreign_key = "project_id"
)]
pub struct NqDeveloper {
    pub id: Id<NqDeveloper>,
    pub name: Option<String>,
}
crate::ser_model!(NqDeveloper);

/// `Publisher::Magazine`: `has_and_belongs_to_many :articles` (join table `articles_magazines`).
#[model(table_name = "magazines")]
#[has_and_belongs_to_many(
    articles: NqArticle,
    join_table = "articles_magazines",
    foreign_key = "magazine_id",
    association_foreign_key = "article_id"
)]
pub struct NqMagazine {
    pub id: Id<NqMagazine>,
}
crate::ser_model!(NqMagazine);

/// `Publisher::Article`: `has_and_belongs_to_many :magazines`, `:tags` (a `Tag` outside the
/// namespace, join table `articles_tags`).
#[model(table_name = "articles")]
#[has_and_belongs_to_many(
    magazines: NqMagazine,
    join_table = "articles_magazines",
    foreign_key = "article_id",
    association_foreign_key = "magazine_id"
)]
#[has_and_belongs_to_many(
    tags: crate::schema::t::Tag,
    join_table = "articles_tags",
    foreign_key = "article_id",
    association_foreign_key = "tag_id"
)]
pub struct NqArticle {
    pub id: Id<NqArticle>,
}
crate::ser_model!(NqArticle);

// ---- Author / Post / Comment (eager rows) -----------------------------------------------------

/// `Author` (`author.rb`): `has_many :posts`, `has_many :comments_with_include, -> {
/// includes(:post).where(posts: { type: "Post" }) }, through: :posts, source: :comments`.
#[model(table_name = "authors")]
#[has_many(posts: NqPost, foreign_key = author_id)]
#[has_many(author_favorites: NqAuthorFavorite, foreign_key = author_id)]
#[has_many(
    comments_with_include: NqComment,
    through = posts,
    source = comments,
    scope = |q| q.includes(NqComment::post)
)]
pub struct NqAuthor {
    pub id: Id<NqAuthor>,
    pub name: String,
}
crate::ser_model!(NqAuthor);

#[model(table_name = "author_favorites")]
#[belongs_to(author: NqAuthor)]
pub struct NqAuthorFavorite {
    pub id: Id<NqAuthorFavorite>,
    pub author_id: Option<Id<NqAuthor>>,
    pub favorite_author_id: Option<i32>,
}
crate::ser_model!(NqAuthorFavorite);

/// `Post` (`post.rb`): `belongs_to :author`, `has_many :comments`, `has_many :author_favorites,
/// through: :author`.
#[model(table_name = "posts")]
#[belongs_to(author: NqAuthor)]
#[has_many(comments: NqComment, foreign_key = post_id, counter_cache = legacy_comments_count)]
#[has_many(author_favorites: NqAuthorFavorite, through = author, source = author_favorites)]
pub struct NqPost {
    pub id: Id<NqPost>,
    pub author_id: Option<Id<NqAuthor>>,
    pub title: String,
    pub body: String,
    #[column(name = "type")]
    pub type_: Option<String>,
    #[column(default)]
    pub legacy_comments_count: Option<i32>,
}
crate::ser_model!(NqPost);

#[model(table_name = "comments")]
#[belongs_to(post: NqPost)]
pub struct NqComment {
    pub id: Id<NqComment>,
    pub post_id: Id<NqPost>,
    pub body: String,
}
crate::ser_model!(NqComment);

// ---- Club / Membership / Member --------------------------------------------------------------

/// `Club`: `has_one :membership`, `has_many :memberships, inverse_of: false`.
#[model(table_name = "clubs")]
#[has_one(membership: NqMembership, foreign_key = club_id)]
#[has_many(memberships: NqMembership, foreign_key = club_id)]
pub struct NqClub {
    pub id: Id<NqClub>,
    pub name: Option<String>,
}
crate::ser_model!(NqClub);

#[model(table_name = "memberships")]
#[belongs_to(club: NqClub)]
#[belongs_to(member: NqMember)]
pub struct NqMembership {
    pub id: Id<NqMembership>,
    pub club_id: Option<Id<NqClub>>,
    pub member_id: Option<Id<NqMember>>,
}
crate::ser_model!(NqMembership);

#[model(table_name = "members")]
pub struct NqMember {
    pub id: Id<NqMember>,
    pub name: Option<String>,
}
crate::ser_model!(NqMember);

// ---- Car / Engine / Tire ---------------------------------------------------------------------

/// `Car`: `has_many :tires`, `has_many :engines`.
#[model(table_name = "cars")]
#[has_many(tires: NqTire, foreign_key = car_id)]
#[has_many(engines: NqEngine, foreign_key = car_id)]
pub struct NqCar {
    pub id: Id<NqCar>,
    pub name: Option<String>,
}
crate::ser_model!(NqCar);

#[model(table_name = "tires")]
pub struct NqTire {
    pub id: Id<NqTire>,
    pub car_id: Option<Id<NqCar>>,
}
crate::ser_model!(NqTire);

#[model(table_name = "engines")]
pub struct NqEngine {
    pub id: Id<NqEngine>,
    pub car_id: Option<Id<NqCar>>,
}
crate::ser_model!(NqEngine);

/// `Book`: `belongs_to :author`.
#[model(table_name = "books")]
#[belongs_to(author: NqAuthor)]
pub struct NqBook {
    pub id: Id<NqBook>,
    pub author_id: Option<Id<NqAuthor>>,
    pub name: Option<String>,
}
crate::ser_model!(NqBook);

// ---- Author with books (transactions retry row) ------------------------------------------------

/// `Author` with every column Rails records, and `has_many :books`.
#[model(table_name = "authors")]
#[has_many(books: NqOwnedBook, foreign_key = author_id)]
pub struct NqFullAuthor {
    pub id: Id<NqFullAuthor>,
    pub name: String,
    pub author_address_id: Option<i64>,
    pub author_address_extra_id: Option<i64>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<i32>,
}
crate::ser_model!(NqFullAuthor);

/// `Book`: `belongs_to :author`.
#[model(table_name = "books")]
#[belongs_to(author: NqFullAuthor)]
pub struct NqOwnedBook {
    pub id: Id<NqOwnedBook>,
    pub author_id: Option<Id<NqFullAuthor>>,
}
crate::ser_model!(NqOwnedBook);

// ---- Human with a face and interests (presence / absence of an association) -----------------------

/// `Boy < Human`: `has_one :face`, `has_many :interests`.
#[model(table_name = "humans")]
#[has_one(face: NqBoyFace, foreign_key = human_id)]
#[has_many(interests: NqBoyInterest, foreign_key = human_id)]
pub struct NqBoy {
    pub id: Id<NqBoy>,
    pub name: Option<String>,
}
crate::ser_model!(NqBoy);

/// `Face`.
#[model(table_name = "faces")]
#[belongs_to(boy: NqBoy, foreign_key = human_id)]
pub struct NqBoyFace {
    pub id: Id<NqBoyFace>,
    pub human_id: Option<Id<NqBoy>>,
}
crate::ser_model!(NqBoyFace);

/// `Interest`.
#[model(table_name = "interests")]
#[belongs_to(boy: NqBoy, foreign_key = human_id)]
pub struct NqBoyInterest {
    pub id: Id<NqBoyInterest>,
    pub human_id: Option<Id<NqBoy>>,
}
crate::ser_model!(NqBoyInterest);

/// `RichPerson` (`person.rb`): `people` with the optimistic lock and `has_and_belongs_to_many
/// :treasures, join_table: "peoples_treasures"`.
#[model(table_name = "people")]
#[has_and_belongs_to_many(
    treasures: NqTreasure,
    join_table = "peoples_treasures",
    foreign_key = "rich_person_id",
    association_foreign_key = "treasure_id"
)]
pub struct RichPerson {
    pub id: Id<RichPerson>,
    pub first_name: String,
    #[lock_version]
    pub lock_version: i32,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(RichPerson);

/// `Treasure` (`treasure.rb`) as the habtm target of `RichPerson`.
#[model(table_name = "treasures")]
pub struct NqTreasure {
    pub id: Id<NqTreasure>,
    pub name: Option<String>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub looter_type: Option<String>,
    pub looter_id: Option<i64>,
    pub ship_id: Option<i64>,
}
crate::ser_model!(NqTreasure);
