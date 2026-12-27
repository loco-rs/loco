//! Unit Z1 (D131): the `DATS` models of `test/models/dats/*.rb` (Deprecated Associations Test
//! Suite), over the tables of the generated skeleton. `deprecated: true` is the bare flag
//! `deprecated` on a declaration. Where Rails writes `through:` with `source:` naming a deprecated
//! association of another model, the same names are used here.
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `DATS::Car` (`car.rb`).
#[model(table_name = "cars")]
#[has_many(tires: Tire, foreign_key = car_id, dependent = delete)]
#[has_many(deprecated_tires: Tire, foreign_key = car_id, dependent = delete, deprecated)]
#[has_one(bulb: Bulb, foreign_key = car_id, dependent = delete)]
#[has_one(deprecated_bulb: Bulb, foreign_key = car_id, dependent = delete, deprecated)]
pub struct Car {
    pub id: Id<Car>,
    pub person_id: Option<i64>,
    pub name: Option<String>,
    pub engines_count: Option<i32>,
    #[column(default)]
    pub wheels_count: i32,
    pub wheels_owned_at: Option<NaiveDateTime>,
    pub bulbs_count: Option<i32>,
    pub custom_tires_count: Option<i32>,
    #[column(default)]
    pub lock_version: i32,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(Car);

/// `DATS::Tire` (`tire.rb`).
#[model(table_name = "tires")]
pub struct Tire {
    pub id: Id<Tire>,
    pub car_id: Option<Id<Car>>,
}
crate::ser_model!(Tire);

/// `DATS::Bulb` (`bulb.rb`): `belongs_to :car` and `:deprecated_car` (the same foreign key).
#[model(table_name = "bulbs")]
#[belongs_to(car: Car, touch)]
#[belongs_to(deprecated_car: Car, foreign_key = car_id, touch, deprecated)]
pub struct Bulb {
    #[column(name = "ID")]
    pub id: Id<Bulb>,
    pub car_id: Option<Id<Car>>,
    pub name: Option<String>,
    #[column(default)]
    pub frickinawesome: Option<bool>,
    pub color: Option<String>,
}
crate::ser_model!(Bulb);

/// `DATS::AuthorFavorite` (`author_favorite.rb`).
#[model(table_name = "author_favorites")]
pub struct AuthorFavorite {
    pub id: Id<AuthorFavorite>,
    pub author_id: Option<Id<Author>>,
    pub favorite_author_id: Option<i32>,
}
crate::ser_model!(AuthorFavorite);

/// `DATS::Comment` (`comment.rb`).
#[model(table_name = "comments")]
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

/// `DATS::Post` (`post.rb`).
#[model(table_name = "posts")]
#[belongs_to(author: Author)]
#[has_many(comments: Comment, foreign_key = post_id)]
#[has_many(deprecated_comments: Comment, foreign_key = post_id, deprecated)]
#[has_many(author_favorites: AuthorFavorite, through = author, source = deprecated_author_favorites)]
#[has_one(comment: Comment, foreign_key = post_id)]
#[has_one(deprecated_comment: Comment, foreign_key = post_id, deprecated)]
#[has_one(author_favorite: AuthorFavorite, through = author, source = deprecated_author_favorite)]
#[has_and_belongs_to_many(categories: Category, join_table = "categories_posts")]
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

/// `DATS::Author` (`author.rb`).
#[model(table_name = "authors")]
#[has_many(posts: Post, foreign_key = author_id)]
#[has_many(deprecated_posts: Post, foreign_key = author_id, deprecated)]
#[has_many(comments: Comment, through = posts, source = comments)]
#[has_many(deprecated_has_many_through: Comment, through = posts, source = comments, deprecated)]
#[has_many(deprecated_through: Comment, through = deprecated_posts, source = comments)]
#[has_many(deprecated_source: Comment, through = posts, source = deprecated_comments)]
#[has_many(deprecated_all: Comment, through = deprecated_posts, source = deprecated_comments, deprecated)]
#[has_many(author_favorites: AuthorFavorite, foreign_key = author_id)]
#[has_many(deprecated_author_favorites: AuthorFavorite, foreign_key = author_id, deprecated)]
#[has_many(deprecated_nested: AuthorFavorite, through = posts, source = author_favorites)]
#[has_one(post: Post, foreign_key = author_id)]
#[has_one(deprecated_post: Post, foreign_key = author_id, deprecated)]
#[has_one(comment: Comment, through = post, source = comment)]
#[has_one(deprecated_has_one_through: Comment, through = post, source = comment, deprecated)]
#[has_one(deprecated_through1: Comment, through = deprecated_post, source = comment)]
#[has_one(deprecated_source1: Comment, through = post, source = deprecated_comment)]
#[has_one(deprecated_all1: Comment, through = deprecated_post, source = deprecated_comment, deprecated)]
#[has_one(author_favorite: AuthorFavorite, foreign_key = author_id)]
#[has_one(deprecated_author_favorite: AuthorFavorite, foreign_key = author_id, deprecated)]
#[has_one(deprecated_nested1: AuthorFavorite, through = post, source = author_favorite)]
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

/// `DATS::Category` (`category.rb`): `has_and_belongs_to_many :posts` and `:deprecated_posts`.
#[model(table_name = "categories")]
#[has_and_belongs_to_many(posts: Post, join_table = "categories_posts")]
#[has_and_belongs_to_many(deprecated_posts: Post, join_table = "categories_posts", deprecated)]
pub struct Category {
    pub id: Id<Category>,
    pub name: String,
    #[column(name = "type")]
    pub type_: Option<String>,
    #[column(default)]
    pub categorizations_count: Option<i32>,
}
crate::ser_model!(Category);
