//! Unit T4 (D179): models for the `has_many :through` remainder of
//! `associations/has_many_through_associations_test.rb`.
#![allow(missing_docs)]

use loco_orm::prelude::*;

// ---- books, subscriptions, subscribers (string key `nick`) -----------------------------------

/// `Book`: `has_many :subscriptions`, `has_many :subscribers, through: :subscriptions`.
#[model(table_name = "books")]
#[has_many(subscriptions: Subscription, foreign_key = book_id)]
#[has_many(subscribers: Subscriber, through = subscriptions, source = subscriber)]
pub struct Book {
    pub id: Id<Book>,
    pub name: Option<String>,
}
crate::ser_model!(Book);

/// `Subscription`: `belongs_to :subscriber, counter_cache: :books_count`, `belongs_to :book`.
#[model(table_name = "subscriptions")]
#[belongs_to(subscriber: Subscriber, counter_cache = books_count)]
#[belongs_to(book: Book)]
pub struct Subscription {
    pub id: Id<Subscription>,
    pub subscriber_id: Option<String>,
    pub book_id: Option<Id<Book>>,
}
crate::ser_model!(Subscription);

/// `Subscriber`, keyed on the string `nick`.
#[model(table_name = "subscribers")]
#[has_many(subscriptions: Subscription, foreign_key = subscriber_id)]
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

// ---- named categories: `belongs_to :named_category, primary_key: :name` ----------------------

/// `Category`.
#[model(table_name = "categories")]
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
#[model(table_name = "categorizations")]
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

/// `Author`: `has_many :categorizations`, `has_many :named_categories, through: :categorizations`,
/// `has_many :essays, primary_key: :name, as: :writer` (the `writer_type` / `writer_id` pair is
/// read by the relation filter) and the categories and owners through them.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "authors")]
#[has_many(categorizations: Categorization, foreign_key = author_id)]
#[has_many(named_categories: Category, through = categorizations, source = named_category)]
#[has_many(essays: Essay, foreign_key = writer_id, primary_key = name, scope = |q| q.filter(Essay::writer_type.eq("Author")))]
#[has_many(essay_categories: Category, through = essays, source = category)]
#[has_many(essay_owners: Owner, through = essays, source = owner)]
#[has_many(posts: LazyPost, foreign_key = author_id)]
#[has_many(lazy_readers_skimmers_or_not: LazyReader, through = posts, source = lazy_readers_skimmers_or_not)]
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

/// `Person`: `has_many :references`, `has_many :jobs, through: :references`, `has_many :agents`
/// (`foreign_key: "primary_contact_id"`) and `has_many :agents_of_agents, through: :agents,
/// source: :agents`.
#[model(table_name = "people")]
#[has_many(references: Reference, foreign_key = person_id)]
#[has_many(jobs: Job, through = references, source = job)]
#[has_many(jobs_with_dependent_destroy: Job, through = references, source = job, dependent = delete)]
#[has_many(agents: Person, foreign_key = primary_contact_id)]
pub struct Person {
    pub id: Id<Person>,
    pub first_name: String,
    pub primary_contact_id: Option<i64>,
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

/// A `jobs` row.
#[model(table_name = "jobs")]
pub struct Job {
    pub id: Id<Job>,
    pub ideal_reference_id: Option<i32>,
}
crate::ser_model!(Job);

/// `Reference`: `belongs_to :person`, `belongs_to :job`.
#[model(table_name = "references", callbacks)]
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

/// `people` without the `lock_version` column, so the hook's write is one statement and can run on
/// whichever executor the delete runs on.
#[model(table_name = "people")]
pub struct PersonComments {
    pub id: Id<PersonComments>,
    pub comments: Option<String>,
}

/// `Reference.make_comments` (a class attribute the test switches on).
pub static MAKE_COMMENTS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// `before_destroy :make_comments`: `person.update comments: "Reference destroyed"` when
/// `Reference.make_comments` is set. The hook writes on the executor the delete runs on.
impl Callbacks for Reference {
    async fn before_destroy_in<E: loco_orm::Primary>(&self, db: &E) -> Result<()> {
        if MAKE_COMMENTS.load(std::sync::atomic::Ordering::SeqCst)
            && let Some(person) = self.person_id
        {
            PersonComments::filter(PersonComments::id.eq(Id::new(*person.get())))
                .change()
                .set(PersonComments::comments, "Reference destroyed".to_owned())
                .update_all()
                .on(db)
                .await?;
        }
        Ok(())
    }
}

// ---- companies, contracts, developers ----------------------------------------------------------

/// `Developer`: `validates_length_of :name, within: 3..20`.
#[model(table_name = "developers")]
pub struct Developer {
    pub id: Id<Developer>,
    #[validate(length(minimum = 3, maximum = 20))]
    pub name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
    pub firm_id: Option<i64>,
}
crate::ser_model!(Developer);

/// `Company`: `has_many :contracts`, `has_many :developers, through: :contracts`.
#[model(table_name = "companies")]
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
#[model(table_name = "contracts")]
#[belongs_to(developer: Developer)]
#[belongs_to(company: Company)]
pub struct Contract {
    pub id: Id<Contract>,
    pub developer_id: Option<Id<Developer>>,
    pub company_id: Option<Id<Company>>,
}
crate::ser_model!(Contract);

/// `Contract.validate { |r| r.errors.add(:base, "Invalid Contract") }`.
#[model(table_name = "contracts", callbacks)]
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
#[model(table_name = "posts")]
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
#[model(table_name = "readers")]
#[belongs_to(person: ReaderPerson)]
pub struct PostReader {
    pub id: Id<PostReader>,
    pub post_id: Id<Post>,
    pub person_id: Id<ReaderPerson>,
    pub skimmer: Option<bool>,
}
crate::ser_model!(PostReader);

/// A `people` row read through `impatient_people`.
#[model(table_name = "people")]
pub struct ReaderPerson {
    pub id: Id<ReaderPerson>,
    pub first_name: String,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(ReaderPerson);

// ---- essays, owners: `primary_key: :name` with `as: :writer` -----------------------------------

/// `Owner`: `belongs_to :essay, primary_key: :name`.
#[model(table_name = "owners")]
pub struct Owner {
    #[primary_key]
    pub owner_id: i64,
    pub name: Option<String>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
    pub happy_at: Option<NaiveDateTime>,
    pub essay_id: Option<String>,
}
crate::ser_model!(Owner);

/// `Essay`: `belongs_to :writer, primary_key: :name, polymorphic: true`, `belongs_to :category,
/// primary_key: :name`, `has_one :owner, primary_key: :name`.
#[model(table_name = "essays")]
#[belongs_to(category: Category, foreign_key = category_id, primary_key = name)]
#[has_one(owner: Owner, foreign_key = essay_id, primary_key = name)]
pub struct Essay {
    pub id: Id<Essay>,
    pub name: Option<String>,
    pub category_id: Option<String>,
    pub writer_id: Option<String>,
    pub writer_type: Option<String>,
    pub author_id: Option<String>,
}
crate::ser_model!(Essay);

// ---- lazy readers: a source scope over a default scope ------------------------------------------

/// `LazyReader`: `default_scope -> { where(skimmer: true) }`.
#[model(table_name = "readers", default_scope = skimmers_only)]
pub struct LazyReader {
    pub id: Id<LazyReader>,
    pub post_id: Option<i64>,
    pub person_id: Option<i64>,
    #[column(default)]
    pub skimmer: Option<bool>,
    pub first_post_id: Option<i64>,
}
crate::ser_model!(LazyReader);

fn skimmers_only(q: Query<LazyReader>) -> Query<LazyReader> {
    q.filter(LazyReader::skimmer.eq(true))
}

/// `Post`: `has_many :lazy_readers_skimmers_or_not, -> { where(skimmer: [true, false]) },
/// class_name: "LazyReader"`.
#[model(table_name = "posts")]
#[has_many(lazy_readers_skimmers_or_not: LazyReader, foreign_key = post_id,
    scope = |q| q.rewhere(LazyReader::skimmer.in_list([true, false])))]
pub struct LazyPost {
    pub id: Id<LazyPost>,
    pub author_id: Option<Id<Author>>,
    pub title: String,
    pub body: String,
}
crate::ser_model!(LazyPost);

// ---- tagged posts: `has_many :taggings, -> { rewhere(taggable_type: "TaggedPost") }, as: :taggable` ---

/// The class names stored in `posts.type` of the tagged-post family.
#[db_enum]
pub enum WhichTagged {
    #[stored("Post")]
    Post,
    #[stored("TaggedPost")]
    TaggedPost,
}

/// `Post` (the base of `TaggedPost`).
#[model(table_name = "posts", sti(column = type_))]
pub struct TPost {
    pub id: Id<TPost>,
    pub title: String,
    pub body: String,
    #[column(name = "type")]
    pub type_: Option<WhichTagged>,
}
crate::ser_model!(TPost);

/// `TaggedPost < Post`: `has_many :taggings` over the stored `TaggedPost` pair, `has_many
/// :tags, through: :taggings`.
#[model(table_name = "posts", sti(column = type_, kinds = [WhichTagged::TaggedPost], within = [TPost]))]
#[has_many(taggings: Tagging, foreign_key = taggable_id,
    scope = |q| q.filter(Tagging::taggable_type.eq("TaggedPost")))]
#[has_many(tags: Tag, through = taggings, source = tag)]
pub struct TaggedPost {
    pub id: Id<TaggedPost>,
    pub title: String,
    pub body: String,
    #[column(name = "type")]
    pub type_: WhichTagged,
}
crate::ser_model!(TaggedPost);

/// A `tags` row.
#[model(table_name = "tags")]
pub struct Tag {
    pub id: Id<Tag>,
    pub name: Option<String>,
    #[column(default)]
    pub taggings_count: Option<i32>,
}
crate::ser_model!(Tag);

/// A `taggings` row, `taggable` left as the two columns.
#[model(table_name = "taggings")]
#[belongs_to(tag: Tag)]
pub struct Tagging {
    pub id: Id<Tagging>,
    pub tag_id: Option<Id<Tag>>,
    pub taggable_id: Option<i32>,
    pub taggable_type: Option<String>,
}
crate::ser_model!(Tagging);
