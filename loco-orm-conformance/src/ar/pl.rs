//! Unit PL (D207): the models of the rows a standalone preloader and an optional polymorphic
//! reference unblock.
//!
//! - `PlAuthor`, `PlPost`, `PlBook`, `PlEssay`, `PlCategory`: `Preloader.new(.., available_records:)`.
//! - `PlComment` / `PlPerson`: `Comment belongs_to :author, polymorphic: true` (optional) and the
//!   `has_many :comments, as: :author, dependent: :nullify` of `PersonWithPolymorphicDependentNullifyComments`.
//! - `PlSponsor` / `PlMember` / `PlSponsorRaw`: `Sponsor belongs_to :sponsorable, polymorphic: true`.
//! - `PlTagging` and the three post classes of `join_model_test` / `has_many_associations_test`.
//! - `PlWheel` / `PlCarPoly`: `WheelPolymorphicName` with a polymorphic name and a counter cache.
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `Author` (`authors`).
#[model(table_name = "authors")]
pub struct PlAuthor {
    pub id: Id<PlAuthor>,
    pub name: String,
    pub author_address_id: Option<i64>,
    pub author_address_extra_id: Option<i64>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<i32>,
}
crate::ser_model!(PlAuthor);

/// `Post` (`posts`): `belongs_to :author`.
#[model(table_name = "posts")]
#[belongs_to(author: PlAuthor)]
#[has_many(comments: PlComment, foreign_key = post_id)]
pub struct PlPost {
    pub id: Id<PlPost>,
    pub author_id: Option<Id<PlAuthor>>,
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
crate::ser_model!(PlPost);

/// `Book` (`books`): `belongs_to :author`.
#[model(table_name = "books")]
#[belongs_to(author: PlAuthor)]
#[has_one(essay: PlEssay, foreign_key = book_id)]
pub struct PlBook {
    pub id: Id<PlBook>,
    pub author_id: Option<Id<PlAuthor>>,
    pub format: Option<String>,
    pub format_record_id: Option<i32>,
    pub format_record_type: Option<String>,
    pub name: Option<String>,
    #[column(default)]
    pub status: Option<i32>,
    #[column(default)]
    pub last_read: Option<crate::int_enums::LastRead>,
    pub nullable_status: Option<i32>,
    #[column(default)]
    pub language: Option<i32>,
    #[column(default)]
    pub author_visibility: Option<i32>,
    #[column(default)]
    pub illustrator_visibility: Option<i32>,
    #[column(default)]
    pub font_size: Option<i32>,
    #[column(default)]
    pub difficulty: Option<i32>,
    pub rating: Option<f64>,
    #[column(default)]
    pub cover: Option<String>,
    #[column(default)]
    pub symbol_status: Option<String>,
    pub isbn: Option<String>,
    pub external_id: Option<String>,
    pub original_name: Option<String>,
    pub published_on: Option<NaiveDateTime>,
    pub boolean_status: Option<bool>,
    #[column(default)]
    pub tags_count: Option<i32>,
    #[timestamp(none)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
    pub updated_on: Option<Date>,
}
crate::ser_model!(PlBook);

/// `Category` (`categories`).
#[model(table_name = "categories")]
pub struct PlCategory {
    pub id: Id<PlCategory>,
    pub name: String,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub categorizations_count: Option<i32>,
}
crate::ser_model!(PlCategory);

/// `Essay` (`essays`): `belongs_to :category` and `belongs_to :author`, both by name.
#[model(table_name = "essays")]
#[belongs_to(category: PlCategory, foreign_key = category_id, primary_key = name)]
#[belongs_to(author: PlAuthor, foreign_key = author_id, primary_key = name)]
pub struct PlEssay {
    pub id: Id<PlEssay>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub name: Option<String>,
    pub writer_id: Option<String>,
    pub writer_type: Option<String>,
    pub category_id: Option<String>,
    pub author_id: Option<String>,
    pub book_id: Option<Id<PlBook>>,
}
crate::ser_model!(PlEssay);

/// The stored class name of `EssaySpecial`.
#[db_enum]
pub enum PlEssayKind {
    #[stored("EssaySpecial")]
    Special,
}

/// `EssaySpecial < Essay` (`essay.rb`).
#[model(table_name = "essays", sti(column = type_, kinds = [PlEssayKind::Special]))]
pub struct PlEssaySpecial {
    pub id: Id<PlEssaySpecial>,
    #[column(name = "type")]
    pub type_: PlEssayKind,
    pub name: Option<String>,
    pub writer_id: Option<String>,
    pub writer_type: Option<String>,
    pub category_id: Option<String>,
    pub author_id: Option<String>,
    pub book_id: Option<Id<PlBook>>,
}
crate::ser_model!(PlEssaySpecial);

/// `Person` as `PersonWithPolymorphicDependentNullifyComments`: `has_many :comments, as: :author,
/// dependent: :nullify`.
#[model(table_name = "people")]
#[has_many(comments: PlComment, as = author, dependent = nullify)]
pub struct PlPerson {
    pub id: Id<PlPerson>,
    pub first_name: String,
    pub primary_contact_id: Option<i64>,
    #[column(max_len = 1)]
    pub gender: Option<String>,
    pub number1_fan_id: Option<i64>,
    #[column(default)]
    pub lock_version: i32,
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
crate::ser_model!(PlPerson);

/// `Comment` (`comments`): `belongs_to :author, polymorphic: true` (optional).
#[model(table_name = "comments")]
#[belongs_to(post: PlPost)]
pub struct PlComment {
    pub id: Id<PlComment>,
    pub post_id: Id<PlPost>,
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
    #[polymorphic(PlPerson = "PersonWithPolymorphicDependentNullifyComments")]
    pub author: Option<PlCommentAuthor>,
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
crate::ser_model!(PlComment);

/// A `comments` row with the two `author` columns as they are.
#[model(table_name = "comments")]
pub struct PlCommentPlain {
    pub id: Id<PlCommentPlain>,
    pub author_type: Option<String>,
    pub author_id: Option<i64>,
}
crate::ser_model!(PlCommentPlain);

/// `Member` (`members`).
#[model(table_name = "members")]
pub struct PlMember {
    pub id: Id<PlMember>,
    pub name: Option<String>,
    pub member_type_id: Option<i64>,
    pub admittable_type: Option<String>,
    pub admittable_id: Option<i64>,
}
crate::ser_model!(PlMember);

/// `Sponsor` (`sponsors`): `belongs_to :sponsorable, polymorphic: true`, optional here.
#[model(table_name = "sponsors")]
pub struct PlSponsor {
    pub id: Id<PlSponsor>,
    pub club_id: Option<i32>,
    #[polymorphic(PlMember = "Member")]
    pub sponsorable: Option<PlSponsorable>,
    pub sponsor_type: Option<String>,
    pub sponsor_id: Option<i64>,
}
crate::ser_model!(PlSponsor);

/// A `sponsors` row with the two `sponsorable` columns as they are
/// (`sponsor.update!(sponsorable_type: "", sponsorable_id: nil)`).
#[model(table_name = "sponsors")]
pub struct PlSponsorRaw {
    pub id: Id<PlSponsorRaw>,
    pub club_id: Option<i32>,
    pub sponsorable_type: Option<String>,
    pub sponsorable_id: Option<i64>,
    pub sponsor_type: Option<String>,
    pub sponsor_id: Option<i64>,
}
crate::ser_model!(PlSponsorRaw);

/// `PostWithHasManyNullify`: `has_many :taggings, as: :taggable, dependent: :nullify`.
#[model(table_name = "posts")]
#[has_many(taggings: PlTagging, as = taggable, dependent = nullify)]
pub struct PlPostMany {
    pub id: Id<PlPostMany>,
    #[column(default)]
    pub tags_count: Option<i32>,
}
crate::ser_model!(PlPostMany);

/// `PostWithHasOneNullify`: `has_one :tagging, as: :taggable, dependent: :nullify`.
#[model(table_name = "posts")]
#[has_one(tagging: PlTagging, as = taggable, dependent = nullify)]
pub struct PlPostOne {
    pub id: Id<PlPostOne>,
    #[column(default)]
    pub tags_count: Option<i32>,
}
crate::ser_model!(PlPostOne);

/// `Post` with `has_many :taggings, as: :taggable` and the counter its taggings keep.
#[model(table_name = "posts")]
#[has_many(taggings: PlTagging, as = taggable)]
pub struct PlPostCounted {
    pub id: Id<PlPostCounted>,
    #[column(default)]
    pub tags_count: Option<i32>,
}
crate::ser_model!(PlPostCounted);

/// `Tagging` (`taggings`): `belongs_to :taggable, polymorphic: true, counter_cache: :tags_count`,
/// optional here (a deleted `has_many` row clears it).
#[model(table_name = "taggings")]
pub struct PlTagging {
    pub id: Id<PlTagging>,
    pub tag_id: Option<i32>,
    pub super_tag_id: Option<i32>,
    #[polymorphic(PlPostMany = "PostWithHasManyNullify", PlPostOne = "PostWithHasOneNullify", PlPostCounted = "Post", counter_cache = tags_count)]
    pub taggable: Option<PlTaggable>,
    pub comment: Option<String>,
    #[column(name = "type")]
    pub type_: Option<String>,
}
crate::ser_model!(PlTagging);

/// `CarPolymorphicName`: `self.polymorphic_name` is `"polymorphic_car"`.
#[model(table_name = "cars")]
#[has_many(wheels: PlWheel, as = wheelable)]
pub struct PlCarPoly {
    pub id: Id<PlCarPoly>,
    #[column(default)]
    pub wheels_count: i32,
    pub wheels_owned_at: Option<NaiveDateTime>,
    #[column(default)]
    pub lock_version: i32,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(PlCarPoly);

/// `WheelPolymorphicName`: `belongs_to :wheelable, polymorphic: true, counter_cache: :wheels_count`.
#[model(table_name = "wheels")]
pub struct PlWheel {
    pub id: Id<PlWheel>,
    pub size: Option<i32>,
    #[polymorphic(PlCarPoly = "polymorphic_car", counter_cache = wheels_count)]
    pub wheelable: Option<PlWheelable>,
}
crate::ser_model!(PlWheel);
