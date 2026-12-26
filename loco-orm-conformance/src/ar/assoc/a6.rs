//! Unit A6 (D185): `posts` / `comments` for the preloader rows of `associations_test.rb`.
//! `Comment#label` is `enum :label, [:default, :child]`: Rails records the name, the column
//! holds the index.
#![allow(missing_docs)]

use loco_orm::prelude::*;

#[model(table_name = "posts")]
#[has_many(comments: PComment, foreign_key = post_id)]
#[has_many(category_posts: CategoryPost, foreign_key = post_id)]
#[has_many(hmt_special_categories: SpecialCategory, through = category_posts, source = category, scope = |q| q.filter(SpecialCategory::type_.eq("SpecialCategory")).filter(SpecialCategory::name.is_not_null()))]
pub struct PPost {
    pub id: Id<PPost>,
    pub author_id: Option<i64>,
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
crate::ser_model!(PPost);

#[model(table_name = "comments")]
#[belongs_to(post: PPost)]
pub struct PComment {
    pub id: Id<PComment>,
    pub post_id: Id<PPost>,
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
impl crate::ser::Ser for PComment {
    #[allow(
        clippy::cast_possible_truncation,
        reason = "the value is a small non-negative test count or fixture number; the cast cannot truncate on any target the suite runs on"
    )]
    #[allow(
        clippy::cast_sign_loss,
        reason = "the value is a small non-negative test count or fixture number"
    )]
    fn ser(&self) -> serde_json::Value {
        let mut v = crate::ser::record(self);
        if let Some(label) = v["attributes"]["label"].as_i64() {
            v["attributes"]["label"] = serde_json::json!(["default", "child"][label as usize]);
        }
        v
    }
}

/// `FirstPost` (`first_post.rb`, over `posts`) and `Author#first_posts`.
#[model(table_name = "posts")]
pub struct FirstPost {
    pub id: Id<FirstPost>,
    pub author_id: Option<Id<FirstAuthor>>,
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
crate::ser_model!(FirstPost);

#[model(table_name = "authors")]
#[has_many(first_posts: FirstPost, foreign_key = author_id, scope = |q| q.filter(FirstPost::id.eq(Id::new(1))))]
pub struct FirstAuthor {
    pub id: Id<FirstAuthor>,
    pub name: String,
}
crate::ser_model!(FirstAuthor);

/// `Comment#ordinary_post` / `Comment#author` (`has_one :author, through: :post`) over `comments`.
#[model(table_name = "comments")]
#[belongs_to(ordinary_post: MPost, foreign_key = post_id)]
#[has_one(author: MAuthor, through = ordinary_post, source = author)]
pub struct MComment {
    pub id: Id<MComment>,
    pub post_id: Id<MPost>,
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
crate::ser_model!(MComment);

#[model(table_name = "posts")]
#[belongs_to(author: MAuthor)]
pub struct MPost {
    pub id: Id<MPost>,
    pub author_id: Option<Id<MAuthor>>,
    pub title: String,
    pub body: String,
}

#[model(table_name = "authors")]
pub struct MAuthor {
    pub id: Id<MAuthor>,
    pub name: String,
}

/// `CategoryPost` (`categories_posts`) and `SpecialCategory < Category` (`categories`).
#[model(table_name = "categories_posts")]
#[belongs_to(category: SpecialCategory)]
pub struct CategoryPost {
    pub id: Id<CategoryPost>,
    pub category_id: Id<SpecialCategory>,
    pub post_id: Id<PPost>,
}

#[model(table_name = "categories")]
pub struct SpecialCategory {
    pub id: Id<SpecialCategory>,
    pub name: String,
    #[column(name = "type")]
    pub type_: Option<String>,
    #[column(default)]
    pub categorizations_count: Option<i32>,
}
crate::ser_model!(SpecialCategory);

/// `Human` / `Interest` with `inverse_of` (`human.rb`, `interest.rb`). `Human#add_callback_called`
/// is a Ruby attribute (`attr_accessor`, false until the add callback runs); the record shows it.
#[model(table_name = "humans")]
#[has_many(interests: AInterest, foreign_key = human_id, inverse_of = human)]
pub struct AHuman {
    pub id: Id<AHuman>,
    pub name: Option<String>,
}
impl crate::ser::Ser for AHuman {
    fn ser(&self) -> serde_json::Value {
        let mut v = crate::ser::record(self);
        v["attributes"]["add_callback_called"] = serde_json::json!(false);
        v
    }
}

#[model(table_name = "interests")]
#[belongs_to(human: AHuman, inverse_of = interests)]
pub struct AInterest {
    pub id: Id<AInterest>,
    pub topic: Option<String>,
    pub human_id: Option<Id<AHuman>>,
}
crate::ser_model!(AInterest);
