//! Unit QR (D449): the models of the nested preloads under a polymorphic reference
//! (`Sponsor.preload(sponsorable: [:post, :membership])`, `eager_test.rb` L1636 / L1647).
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `Sponsor` (`sponsors`): `belongs_to :sponsorable, polymorphic: true`, closed over `Author` and
/// `Member`, the two types the tests preload through.
#[model(table_name = "sponsors")]
pub struct MpSponsor {
    pub id: Id<MpSponsor>,
    pub club_id: Option<i32>,
    #[polymorphic(MpAuthor = "Author", MpMember = "Member")]
    pub sponsorable: Option<MpSponsorable>,
    pub sponsor_type: Option<String>,
    pub sponsor_id: Option<i64>,
}
crate::ser_model!(MpSponsor);

/// `Author`: `has_one :post`. A `Member` has no such association, so the preload names it under
/// the `Author` variant only.
#[model(table_name = "authors")]
#[has_one(post: MpPost, foreign_key = author_id)]
#[has_many(essays: MpEssay, foreign_key = writer_id, primary_key = name, scope = |q| q.filter(MpEssay::writer_type.eq("Author")))]
pub struct MpAuthor {
    pub id: Id<MpAuthor>,
    pub name: String,
    pub author_address_id: Option<i64>,
    pub author_address_extra_id: Option<i64>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<i32>,
}
crate::ser_model!(MpAuthor);

/// `Post`: `belongs_to :author`, `has_one :first_comment, -> { order("id ASC") }`.
#[model(table_name = "posts")]
#[belongs_to(author: MpAuthor)]
#[has_one(first_comment: MpComment, foreign_key = post_id, scope = |q| q.order(MpComment::id))]
#[has_many(comments: MpPolyComment, foreign_key = post_id)]
pub struct MpPost {
    pub id: Id<MpPost>,
    pub author_id: Option<Id<MpAuthor>>,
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
crate::ser_model!(MpPost);

/// `Comment` (`comments`), read by `first_comment`.
#[model(table_name = "comments")]
pub struct MpComment {
    pub id: Id<MpComment>,
    pub post_id: Id<MpPost>,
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
crate::ser_model!(MpComment);

/// `Member`: `has_one :membership`.
#[model(table_name = "members")]
#[has_one(membership: MpMembership, foreign_key = member_id)]
pub struct MpMember {
    pub id: Id<MpMember>,
    pub name: Option<String>,
    pub member_type_id: Option<i64>,
    pub admittable_type: Option<String>,
    pub admittable_id: Option<i64>,
}
crate::ser_model!(MpMember);

#[model(table_name = "memberships")]
pub struct MpMembership {
    pub id: Id<MpMembership>,
    pub club_id: Option<i64>,
    pub member_id: Option<Id<MpMember>>,
}
crate::ser_model!(MpMembership);

/// `Essay` (`essays`), written by an author by name (`has_many :essays, primary_key: :name`).
#[model(table_name = "essays")]
pub struct MpEssay {
    pub id: Id<MpEssay>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub name: Option<String>,
    pub writer_id: Option<String>,
    pub writer_type: Option<String>,
    pub category_id: Option<String>,
    pub author_id: Option<String>,
    pub book_id: Option<i32>,
}
crate::ser_model!(MpEssay);

/// `Person` (`people`): the other type a comment's author can be. It has no `essays`, which is
/// the point of the three-level row: the nested step names the `Author` variant only.
#[model(table_name = "people")]
pub struct MpPerson {
    pub id: Id<MpPerson>,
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
crate::ser_model!(MpPerson);

/// `Comment` with `belongs_to :author, polymorphic: true` (optional), closed over `Author` and
/// `Person`.
#[model(table_name = "comments")]
pub struct MpPolyComment {
    pub id: Id<MpPolyComment>,
    pub post_id: Id<MpPost>,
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
    #[polymorphic(MpAuthor = "Author", MpPerson = "Person")]
    pub author: Option<MpPolyCommentAuthor>,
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
crate::ser_model!(MpPolyComment);

// ---- `EagerLoadPolyAssocsTest` (`eager_load_nested_include_test.rb`) --------------------------

#[model(table_name = "circles")]
pub struct MpCircle {
    pub id: Id<MpCircle>,
}
crate::ser_model!(MpCircle);

#[model(table_name = "squares")]
pub struct MpSquare {
    pub id: Id<MpSquare>,
}
crate::ser_model!(MpSquare);

#[model(table_name = "triangles")]
pub struct MpTriangle {
    pub id: Id<MpTriangle>,
}
crate::ser_model!(MpTriangle);

#[model(table_name = "non_poly_ones")]
pub struct MpNonPolyOne {
    pub id: Id<MpNonPolyOne>,
}
crate::ser_model!(MpNonPolyOne);

#[model(table_name = "non_poly_twos")]
pub struct MpNonPolyTwo {
    pub id: Id<MpNonPolyTwo>,
}
crate::ser_model!(MpNonPolyTwo);

/// `PaintColor`: `belongs_to :non_poly, class_name: "NonPolyOne"`.
#[model(table_name = "paint_colors")]
#[belongs_to(non_poly: MpNonPolyOne, foreign_key = non_poly_one_id)]
pub struct MpPaintColor {
    pub id: Id<MpPaintColor>,
    pub non_poly_one_id: Option<Id<MpNonPolyOne>>,
}
crate::ser_model!(MpPaintColor);

/// `PaintTexture`: `belongs_to :non_poly, class_name: "NonPolyTwo"`.
#[model(table_name = "paint_textures")]
#[belongs_to(non_poly: MpNonPolyTwo, foreign_key = non_poly_two_id)]
pub struct MpPaintTexture {
    pub id: Id<MpPaintTexture>,
    pub non_poly_two_id: Option<Id<MpNonPolyTwo>>,
}
crate::ser_model!(MpPaintTexture);

/// `ShapeExpression`: `belongs_to :shape, polymorphic: true` and `belongs_to :paint,
/// polymorphic: true`.
#[model(table_name = "shape_expressions")]
pub struct MpShapeExpression {
    pub id: Id<MpShapeExpression>,
    #[polymorphic(MpPaintColor = "PaintColor", MpPaintTexture = "PaintTexture")]
    pub paint: Option<MpPaint>,
    #[polymorphic(MpCircle = "Circle", MpSquare = "Square", MpTriangle = "Triangle")]
    pub shape: Option<MpShape>,
}
crate::ser_model!(MpShapeExpression);
