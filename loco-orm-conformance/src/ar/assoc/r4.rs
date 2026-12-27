//! Unit R4 (D175): models of the `relation/where_test` and `relation/update_all_test` ports.
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `author_address.rb`: the key an author points at.
#[model(table_name = "author_addresses")]
#[has_one(author: R4Author, foreign_key = author_address_id)]
pub struct R4AuthorAddress {
    pub id: Id<R4AuthorAddress>,
}
crate::ser_model!(R4AuthorAddress);

/// `Author`: `has_many :posts`, `:comments, through: :posts`, `:categorizations`,
/// `:categories, through: :categorizations`, `belongs_to :author_address`.
#[model(table_name = "authors")]
#[has_many(posts: R4Post, foreign_key = author_id)]
#[has_many(comments: R4Comment, through = posts, source = comments)]
#[has_many(categorizations: R4Categorization, foreign_key = author_id)]
#[has_many(categories: R4Category, through = categorizations, source = category)]
pub struct R4Author {
    pub id: Id<R4Author>,
    pub name: String,
    pub author_address_id: Option<Id<R4AuthorAddress>>,
    pub author_address_extra_id: Option<i64>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<i32>,
}
crate::ser_model!(R4Author);

#[model(table_name = "posts")]
#[belongs_to(author: R4Author)]
#[has_many(comments: R4Comment, foreign_key = post_id)]
#[has_many(taggings: R4Tagging, as = taggable)]
#[has_many(labelled_comments: R4LabelledComment, foreign_key = post_id)]
pub struct R4Post {
    pub id: Id<R4Post>,
    pub author_id: Option<Id<R4Author>>,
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

#[scopes]
impl R4Post {
    /// `scope :tagged_with, ->(id) { joins(:taggings).where(taggings: { tag_id: id }) }`.
    #[scope]
    pub fn tagged_with(q: Query<R4Post>, id: Id<R4Tag>) -> Query<R4Post, (R4Post, R4Tagging)> {
        q.joins(R4Post::taggings).filter(R4Tagging::tag_id.eq(id))
    }
}
crate::ser_model!(R4Post);

#[model(table_name = "comments")]
#[belongs_to(post: R4Post, counter_cache = legacy_comments_count)]
#[belongs_to(parent: R4Comment, foreign_key = parent_id)]
pub struct R4Comment {
    pub id: Id<R4Comment>,
    pub post_id: Id<R4Post>,
    pub body: String,
    #[column(name = "type")]
    pub type_: Option<String>,
    #[column(default)]
    pub label: Option<i32>,
    #[column(default)]
    pub tags_count: Option<i32>,
    #[column(default)]
    pub children_count: Option<i32>,
    pub parent_id: Option<Id<R4Comment>>,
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
}
crate::ser_model!(R4Comment);

/// `enum :label, [:default, :child]` (`comment.rb`).
#[db_enum(int)]
pub enum R4Label {
    Default = 0,
    Child = 1,
}

/// `Comment` with its `label` enum.
#[model(table_name = "comments")]
#[belongs_to(post: R4Post, counter_cache = legacy_comments_count)]
pub struct R4LabelledComment {
    pub id: Id<R4LabelledComment>,
    pub post_id: Id<R4Post>,
    pub body: String,
    #[column(default)]
    pub label: Option<R4Label>,
}

#[model(table_name = "categories")]
pub struct R4Category {
    pub id: Id<R4Category>,
    pub name: String,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub categorizations_count: Option<i32>,
}
crate::ser_model!(R4Category);

#[model(table_name = "categorizations")]
#[belongs_to(category: R4Category)]
#[belongs_to(author: R4Author)]
pub struct R4Categorization {
    pub id: Id<R4Categorization>,
    pub category_id: Option<Id<R4Category>>,
    pub named_category_name: Option<String>,
    pub post_id: Option<i32>,
    pub author_id: Option<Id<R4Author>>,
    pub special: Option<bool>,
}
crate::ser_model!(R4Categorization);

/// `treasure.rb`: `has_many :price_estimates, as: :estimate_of`.
#[model(table_name = "treasures")]
#[has_many(price_estimates: R4PriceEstimate, as = estimate_of)]
#[has_many(price_estimates_of_thing: R4PriceEstimateOfThing, as = estimate_of)]
#[has_many(pet_treasures: R4PetTreasure, foreign_key = treasure_id)]
#[belongs_to(ship: R4Ship)]
pub struct R4Treasure {
    pub id: Id<R4Treasure>,
    pub name: Option<String>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub looter_type: Option<String>,
    pub looter_id: Option<i64>,
    pub ship_id: Option<Id<R4Ship>>,
}
crate::ser_model!(R4Treasure);

/// The `type` of a treasure that is a subclass.
#[db_enum]
pub enum R4TreasureKind {
    #[stored("HiddenTreasure")]
    Hidden,
}

/// `HiddenTreasure < Treasure`: its polymorphic name is its base class's, `Treasure`.
#[model(table_name = "treasures", sti(column = type_, kinds = [R4TreasureKind::Hidden]))]
pub struct R4HiddenTreasure {
    pub id: Id<R4HiddenTreasure>,
    pub name: Option<String>,
    #[column(name = "type")]
    pub type_: R4TreasureKind,
}
crate::ser_model!(R4HiddenTreasure);

#[model(table_name = "cars")]
pub struct R4Car {
    pub id: Id<R4Car>,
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
    #[timestamp(none)]
    pub created_at: NaiveDateTime,
    #[timestamp(none)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(R4Car);

/// `price_estimate.rb`: `belongs_to :estimate_of, polymorphic: true`.
#[model(table_name = "price_estimates")]
pub struct R4PriceEstimate {
    pub id: Id<R4PriceEstimate>,
    #[polymorphic(R4Treasure = "Treasure", R4HiddenTreasure = "Treasure", R4Car = "Car")]
    pub estimate_of: R4PriceEstimateEstimateOf,
    pub price: Option<i32>,
    pub currency: Option<String>,
}
crate::ser_model!(R4PriceEstimate);

/// `price_estimate.rb` read by the two columns of `estimate_of`.
#[model(table_name = "price_estimates")]
pub struct R4PriceEstimateColumns {
    pub id: Id<R4PriceEstimate>,
    pub estimate_of_type: Option<String>,
    pub estimate_of_id: Option<i64>,
}

/// The same table with the model's second polymorphic reference, `belongs_to :thing`. The
/// test schema's `price_estimates` has no `thing_*` columns, so this model is only rendered
/// (`to_sql`), never read.
#[model(table_name = "price_estimates")]
pub struct R4PriceEstimateOfThing {
    pub id: Id<R4PriceEstimateOfThing>,
    #[polymorphic(R4Treasure = "Treasure", R4HiddenTreasure = "Treasure")]
    pub estimate_of: R4PriceEstimateOfThingEstimateOf,
    #[polymorphic(R4Post = "Post")]
    pub thing: R4PriceEstimateOfThingThing,
    pub price: Option<i32>,
    pub currency: Option<String>,
}
crate::ser_model!(R4PriceEstimateOfThing);

#[model(table_name = "cake_designers")]
#[has_one(chef: R4Chef, as = employable)]
pub struct R4CakeDesigner {
    pub id: Id<R4CakeDesigner>,
}
crate::ser_model!(R4CakeDesigner);

/// `chef.rb`: `belongs_to :employable, polymorphic: true`.
#[model(table_name = "chefs")]
pub struct R4Chef {
    pub id: Id<R4Chef>,
    #[polymorphic(R4CakeDesigner = "CakeDesigner")]
    pub employable: R4ChefEmployable,
    pub department_id: Option<i32>,
    pub employable_list_type: Option<String>,
    pub employable_list_id: Option<i32>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(R4Chef);

#[model(table_name = "tags")]
pub struct R4Tag {
    pub id: Id<R4Tag>,
    pub name: Option<String>,
    #[column(default)]
    pub taggings_count: Option<i32>,
}
crate::ser_model!(R4Tag);

/// `tagging.rb`: `belongs_to :taggable, polymorphic: true`.
#[model(table_name = "taggings")]
#[belongs_to(tag: R4Tag)]
pub struct R4Tagging {
    pub id: Id<R4Tagging>,
    pub tag_id: Option<Id<R4Tag>>,
    pub super_tag_id: Option<i32>,
    #[polymorphic(R4Post = "Post")]
    pub taggable: R4TaggingTaggable,
    pub comment: Option<String>,
    #[column(name = "type")]
    pub type_: Option<String>,
}
crate::ser_model!(R4Tagging);

#[model(table_name = "ships")]
pub struct R4Ship {
    pub id: Id<R4Ship>,
    pub name: Option<String>,
    pub pirate_id: Option<i32>,
    pub developer_id: Option<i64>,
    pub update_only_pirate_id: Option<i32>,
    #[column(default)]
    pub treasures_count: Option<i32>,
    #[timestamp(none)]
    pub created_at: Option<NaiveDateTime>,
    pub created_on: Option<NaiveDateTime>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
    pub updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(R4Ship);

/// `pet.rb`: `has_many :pet_treasures`, `has_many :treasures, through: :pet_treasures`.
#[model(table_name = "pets")]
#[has_many(pet_treasures: R4PetTreasure, foreign_key = pet_id)]
#[has_many(treasures: R4Treasure, through = pet_treasures, source = treasure)]
pub struct R4Pet {
    #[primary_key]
    pub pet_id: Id<R4Pet>,
    pub name: Option<String>,
}
crate::ser_model!(R4Pet);

/// `pet_treasure.rb`: `self.table_name = "pets_treasures"`.
#[model(table_name = "pets_treasures")]
#[belongs_to(treasure: R4Treasure)]
#[belongs_to(pet: R4Pet, foreign_key = pet_id)]
pub struct R4PetTreasure {
    pub id: Id<R4PetTreasure>,
    pub treasure_id: Option<Id<R4Treasure>>,
    pub pet_id: Option<Id<R4Pet>>,
    pub rainbow_color: Option<String>,
}
crate::ser_model!(R4PetTreasure);

#[model(table_name = "mentors")]
pub struct R4Mentor {
    pub id: Id<R4Mentor>,
    pub name: Option<String>,
}
crate::ser_model!(R4Mentor);

/// `developer.rb`: `belongs_to :firm`, `belongs_to :mentor`.
#[model(table_name = "developers")]
#[belongs_to(firm: crate::ar::assoc::Company, foreign_key = firm_id)]
#[belongs_to(mentor: R4Mentor)]
pub struct R4Developer {
    pub id: Id<R4Developer>,
    pub name: Option<String>,
    pub first_name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
    pub firm_id: Option<Id<crate::ar::assoc::Company>>,
    pub mentor_id: Option<Id<R4Mentor>>,
    pub legacy_created_at: Option<NaiveDateTime>,
    pub legacy_updated_at: Option<NaiveDateTime>,
    pub legacy_created_on: Option<NaiveDateTime>,
    pub legacy_updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(R4Developer);
