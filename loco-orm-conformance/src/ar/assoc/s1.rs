//! Unit S1 models (D101): Rails models that need an association scope, a
//! `has_and_belongs_to_many`, `dependent` on a `through`, or a nested `through`.
//!
//! Each struct is the Rails model restricted to what a port reads, over the same table as the
//! generated skeleton. Keys that are `integer` on SQLite and `bigint` on Postgres are declared
//! `i64`.
use loco_orm::prelude::*;

/// `Post` (`post.rb`): `has_and_belongs_to_many :categories` over `categories_posts`, and
/// `has_many :scategories, through: :category_posts` over the same table as a model.
#[model(table_name = "posts")]
#[has_many(category_posts: CategoryPost, foreign_key = post_id)]
#[has_many(scategories: Category, through = category_posts, source = category)]
#[has_and_belongs_to_many(categories: Category, join_table = "categories_posts")]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
}
crate::ser_model!(Post);

/// `Category` (`category.rb`).
#[model(table_name = "categories")]
pub struct Category {
    pub id: Id<Category>,
    pub name: String,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub categorizations_count: Option<i32>,
}
crate::ser_model!(Category);

/// `CategoryPost` (`category_post.rb`): `self.table_name = "categories_posts"`.
#[model(table_name = "categories_posts")]
#[belongs_to(category: Category, foreign_key = category_id)]
pub struct CategoryPost {
    pub id: Id<CategoryPost>,
    pub category_id: Id<Category>,
    pub post_id: Id<Post>,
}
crate::ser_model!(CategoryPost);

/// `Job` (`job.rb`).
#[model(table_name = "jobs")]
pub struct Job {
    pub id: Id<Job>,
    pub ideal_reference_id: Option<i32>,
}
crate::ser_model!(Job);

/// `Reference` (`reference.rb`).
#[model(table_name = "references")]
#[belongs_to(job: Job, foreign_key = job_id)]
pub struct Reference {
    pub id: Id<Reference>,
    pub person_id: Option<i64>,
    pub job_id: Option<Id<Job>>,
    pub favorite: Option<bool>,
    #[column(default)]
    pub lock_version: Option<i32>,
}
crate::ser_model!(Reference);

/// `PersonWithDependentDestroyJobs` (`person.rb:52`): `has_many :jobs, through: :references,
/// dependent: :destroy`. `destroy` is `delete` here: each join row is deleted through its own
/// delete.
#[model(table_name = "people")]
#[has_many(references: Reference, foreign_key = person_id)]
#[has_many(jobs: Job, through = references, source = job, dependent = delete)]
pub struct PersonDestroyJobs {
    pub id: Id<PersonDestroyJobs>,
    pub first_name: String,
}
crate::ser_model!(PersonDestroyJobs);

/// `PersonWithDependentDeleteAllJobs` (`person.rb:59`): `dependent: :delete_all`.
#[model(table_name = "people")]
#[has_many(references: Reference, foreign_key = person_id)]
#[has_many(jobs: Job, through = references, source = job, dependent = delete_all)]
pub struct PersonDeleteAllJobs {
    pub id: Id<PersonDeleteAllJobs>,
    pub first_name: String,
}
crate::ser_model!(PersonDeleteAllJobs);

use super::t1::hmt::Person;

/// `Owner` (`owner.rb`), keyed on `owner_id`: `has_many :pets, -> { order "pets.name desc" }`,
/// `has_many :persons, through: :pets`.
#[model(table_name = "owners")]
#[has_many(pets: Pet, foreign_key = owner_id, scope = |q| q.order(Pet::name.desc()))]
#[has_many(persons: Person, through = pets, source = persons)]
pub struct Owner {
    #[primary_key]
    pub owner_id: Id<Owner>,
    pub name: Option<String>,
}
crate::ser_model!(Owner);

/// `Pet` (`pet.rb`), keyed on `pet_id`: `has_many :pet_treasures`, `has_many :treasures,
/// through: :pet_treasures`, `has_many :persons, through: :treasures, source: :looter,
/// source_type: "Person"`.
#[model(table_name = "pets")]
#[belongs_to(owner: Owner, foreign_key = owner_id)]
#[has_many(pet_treasures: PetTreasure, foreign_key = pet_id)]
#[has_many(treasures: Treasure, through = pet_treasures, source = treasure)]
#[has_many(persons: Person, through = treasures, source = looter, source_type = Person)]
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

/// `Treasure` (`treasure.rb`): `belongs_to :looter, polymorphic: true`.
#[model(table_name = "treasures")]
pub struct Treasure {
    pub id: Id<Treasure>,
    pub name: Option<String>,
    #[polymorphic(Person)]
    pub looter: Looter,
    pub ship_id: Option<i64>,
}
crate::ser_model!(Treasure);

/// The same table with plain columns: an optional `#[polymorphic]` is not built, so a treasure with
/// no looter (`Treasure.create!`) is written through this model.
#[model(table_name = "treasures")]
pub struct LootRow {
    pub id: Id<LootRow>,
    pub name: Option<String>,
    pub looter_type: Option<String>,
    pub looter_id: Option<i64>,
}
crate::ser_model!(LootRow);

/// `PetTreasure` (`pet_treasure.rb`): `self.table_name = "pets_treasures"`.
#[model(table_name = "pets_treasures")]
#[belongs_to(pet: Pet, foreign_key = pet_id)]
#[belongs_to(treasure: Treasure, foreign_key = treasure_id)]
pub struct PetTreasure {
    pub id: Id<PetTreasure>,
    pub treasure_id: Option<Id<Treasure>>,
    pub pet_id: Option<Id<Pet>>,
    pub rainbow_color: Option<String>,
}
crate::ser_model!(PetTreasure);
