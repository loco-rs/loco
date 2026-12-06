//! Unit T4 (D179): models for the `has_many :through` remainder of
//! `associations/has_many_through_associations_test.rb`.
#![allow(missing_docs)]

use loco_orm::prelude::*;

// ---- books, subscriptions, subscribers (string key `nick`) -----------------------------------

/// `Book`: `has_many :subscriptions`, `has_many :subscribers, through: :subscriptions`.
#[model(table = "books")]
#[has_many(subscriptions: Subscription, foreign_key = book_id)]
#[has_many(subscribers: Subscriber, through = subscriptions, source = subscriber)]
pub struct Book {
    pub id: Id<Book>,
    pub name: Option<String>,
}
crate::ser_model!(Book);

/// `Subscription`: `belongs_to :subscriber, counter_cache: :books_count`, `belongs_to :book`.
#[model(table = "subscriptions")]
#[belongs_to(subscriber: Subscriber, counter_cache = books_count)]
#[belongs_to(book: Book)]
pub struct Subscription {
    pub id: Id<Subscription>,
    pub subscriber_id: Option<String>,
    pub book_id: Option<Id<Book>>,
}
crate::ser_model!(Subscription);

/// `Subscriber`, keyed on the string `nick`.
#[model(table = "subscribers")]
#[has_many(subscriptions: Subscription, foreign_key = subscriber_id)]
pub struct Subscriber {
    #[key]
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

// ---- named categories: `belongs_to :named_category, primary_key: :name` ----------------------

/// `Category`.
#[model(table = "categories")]
pub struct Category {
    pub id: Id<Category>,
    pub name: String,
    #[column(name = "type")]
    pub type_: Option<String>,
    #[column(default)]
    pub categorizations_count: Option<i32>,
}
crate::ser_model!(Category);

/// `Categorization`: `belongs_to :author`, `belongs_to :named_category, class_name: "Category",
/// primary_key: :name, foreign_key: :named_category_name`.
#[model(table = "categorizations")]
#[belongs_to(author: Author)]
#[belongs_to(named_category: Category, foreign_key = named_category_name, primary_key = name)]
pub struct Categorization {
    pub id: Id<Categorization>,
    pub category_id: Option<i64>,
    pub named_category_name: Option<String>,
    pub post_id: Option<i64>,
    pub author_id: Option<Id<Author>>,
    pub special: Option<bool>,
}
crate::ser_model!(Categorization);

/// `Author`: `has_many :categorizations`, `has_many :named_categories, through: :categorizations`.
#[model(table = "authors")]
#[has_many(categorizations: Categorization, foreign_key = author_id)]
#[has_many(named_categories: Category, through = categorizations, source = named_category)]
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

// ---- people, references, jobs: `dependent: :destroy` on a through ------------------------------

/// `Person`: `has_many :references`, `has_many :jobs, through: :references`, and the
/// `dependent: :destroy` twin.
#[model(table = "people")]
#[has_many(references: Reference, foreign_key = person_id)]
#[has_many(jobs: Job, through = references, source = job)]
#[has_many(jobs_with_dependent_destroy: Job, through = references, source = job, dependent = delete)]
pub struct Person {
    pub id: Id<Person>,
    pub first_name: String,
    pub comments: Option<String>,
    #[column(default)]
    pub lock_version: i32,
    #[column(default)]
    pub insures: i32,
}
crate::ser_model!(Person);

/// A `jobs` row.
#[model(table = "jobs")]
pub struct Job {
    pub id: Id<Job>,
    pub ideal_reference_id: Option<i32>,
}
crate::ser_model!(Job);

/// `Reference`: `belongs_to :person`, `belongs_to :job`.
#[model(table = "references")]
#[belongs_to(person: Person)]
#[belongs_to(job: Job, foreign_key = job_id)]
pub struct Reference {
    pub id: Id<Reference>,
    pub person_id: Option<Id<Person>>,
    pub job_id: Option<Id<Job>>,
    pub favorite: Option<bool>,
    #[column(default)]
    pub lock_version: Option<i32>,
}
crate::ser_model!(Reference);

// ---- companies, contracts, developers ----------------------------------------------------------

/// `Developer`: `validates_length_of :name, within: 3..20`.
#[model(table = "developers")]
pub struct Developer {
    pub id: Id<Developer>,
    #[validate(length(min = 3, max = 20))]
    pub name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
    pub firm_id: Option<i64>,
}
crate::ser_model!(Developer);

/// `Company`: `has_many :contracts`, `has_many :developers, through: :contracts`.
#[model(table = "companies")]
#[has_many(contracts: Contract, foreign_key = company_id)]
#[has_many(developers: Developer, through = contracts, source = developer)]
#[has_many(strict_contracts: StrictContract, foreign_key = company_id)]
#[has_many(strict_developers: Developer, through = strict_contracts, source = developer)]
pub struct Company {
    pub id: Id<Company>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub name: Option<String>,
}
crate::ser_model!(Company);

/// `Contract`: the join of a company and a developer.
#[model(table = "contracts")]
#[belongs_to(developer: Developer)]
#[belongs_to(company: Company)]
pub struct Contract {
    pub id: Id<Contract>,
    pub developer_id: Option<Id<Developer>>,
    pub company_id: Option<Id<Company>>,
}
crate::ser_model!(Contract);

/// `Contract.validate { |r| r.errors.add(:base, "Invalid Contract") }`.
#[model(table = "contracts", callbacks)]
#[belongs_to(developer: Developer)]
#[belongs_to(company: Company)]
pub struct StrictContract {
    pub id: Id<StrictContract>,
    pub developer_id: Option<Id<Developer>>,
    pub company_id: Option<Id<Company>>,
}
crate::ser_model!(StrictContract);

impl Callbacks for StrictContract {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.validate(|_, errors| errors.add_base("contract", "Invalid Contract"));
    }
}

// ---- posts, readers: `impatient_people` through a scoped has_many ------------------------------

/// `Post`: `has_many :readers`, `has_many :skimmers, -> { where skimmer: true }, class_name:
/// "Reader"`, `has_many :impatient_people, through: :skimmers, source: :person`.
#[model(table = "posts")]
#[has_many(readers: PostReader, foreign_key = post_id)]
#[has_many(skimmers: PostReader, foreign_key = post_id, scope = |q| q.filter(PostReader::skimmer.eq(true)))]
#[has_many(impatient_people: ReaderPerson, through = skimmers, source = person)]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
    pub body: String,
}
crate::ser_model!(Post);

/// A `readers` row.
#[model(table = "readers")]
#[belongs_to(person: ReaderPerson)]
pub struct PostReader {
    pub id: Id<PostReader>,
    pub post_id: Id<Post>,
    pub person_id: Id<ReaderPerson>,
    pub skimmer: Option<bool>,
}
crate::ser_model!(PostReader);

/// A `people` row read through `impatient_people`.
#[model(table = "people")]
pub struct ReaderPerson {
    pub id: Id<ReaderPerson>,
    pub first_name: String,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(ReaderPerson);
