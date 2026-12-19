//! Unit I2 (D165): the models of `counter_cache_test.rb` and the STI rows of
//! `inheritance_test.rb` that earlier units left deferred. Each model is its own struct over a
//! fixture table, restricted to what a port reads.
//!
//! A has_many names its owner's count column with `counter_cache = col` (Rails reads it from the
//! child's `belongs_to`); `reset_counters` takes the relation.
#![allow(missing_docs)]

use loco_orm::prelude::*;

// ---- topics: Topic, Reply, UniqueReply, SpecialTopic, SpecialReply ---------------------------

#[db_enum]
pub enum WhichTopic {
    #[stored("Reply")]
    Reply,
    #[stored("SpecialReply")]
    SpecialReply,
    #[stored("UniqueReply")]
    UniqueReply,
    #[stored("SpecialTopic")]
    SpecialTopic,
    #[stored("SillyReply")]
    SillyReply,
}

macro_rules! topic {
    ($(#[$m:meta])* $name:ident, $parent:ty, $($kind:tt)+) => {
        $(#[$m])*
        pub struct $name {
            pub id: Id<$name>,
            pub title: Option<String>,
            pub written_on: Option<NaiveDateTime>,
            #[column(default)]
            pub replies_count: Option<i32>,
            #[column(default)]
            pub unique_replies_count: Option<i32>,
            pub parent_id: Option<Id<$parent>>,
            #[column(name = "type")]
            pub type_: $($kind)+,
            #[timestamp(created)]
            pub created_at: Option<NaiveDateTime>,
            #[timestamp(updated)]
            pub updated_at: Option<NaiveDateTime>,
        }
        crate::ser_model!($name);
    };
}

topic! {
    /// `Topic`: `has_many :replies` / `:unique_replies`, `foreign_key: "parent_id"`.
    #[model(table_name = "topics", sti(column = type_))]
    #[has_many(replies: Reply, foreign_key = parent_id, counter_cache = replies_count)]
    #[has_many(unique_replies: UniqueReply, foreign_key = parent_id, counter_cache = unique_replies_count)]
    Topic, Topic, Option<WhichTopic>
}

topic! {
    /// `Reply < Topic`: `belongs_to :topic, foreign_key: "parent_id", counter_cache: true`.
    #[model(table_name = "topics", sti(column = type_, kinds = [WhichTopic::Reply], within = [Topic]))]
    #[belongs_to(topic: Topic, foreign_key = parent_id, counter_cache = replies_count)]
    #[has_many(replies: SillyReply, foreign_key = parent_id, counter_cache = replies_count)]
    Reply, Topic, WhichTopic
}

topic! {
    /// `SillyReply < Topic`: `belongs_to :reply, foreign_key: "parent_id", counter_cache: :replies_count`.
    #[model(table_name = "topics", sti(column = type_, kinds = [WhichTopic::SillyReply], within = [Topic]))]
    #[belongs_to(reply: Reply, foreign_key = parent_id, counter_cache = replies_count)]
    SillyReply, Reply, WhichTopic
}

topic! {
    /// `UniqueReply < Reply`: counts into `unique_replies_count` (`belongs_to :topic,
    /// counter_cache: true` over `unique_replies`).
    #[model(table_name = "topics", sti(column = type_, kinds = [WhichTopic::UniqueReply], within = [Topic]))]
    #[belongs_to(topic: Topic, foreign_key = parent_id, counter_cache = unique_replies_count)]
    UniqueReply, Topic, WhichTopic
}

topic! {
    /// `SpecialTopic < Topic`: `has_many :special_replies, foreign_key: "parent_id"`.
    #[model(table_name = "topics", sti(column = type_, kinds = [WhichTopic::SpecialTopic], within = [Topic]))]
    #[has_many(special_replies: SpecialReply, foreign_key = parent_id, counter_cache = replies_count)]
    SpecialTopic, Topic, WhichTopic
}

topic! {
    /// `SpecialReply < Reply`: `belongs_to :special_topic, foreign_key: "parent_id",
    /// counter_cache: "replies_count"`.
    #[model(table_name = "topics", sti(column = type_, kinds = [WhichTopic::SpecialReply], within = [Topic]))]
    #[belongs_to(special_topic: SpecialTopic, foreign_key = parent_id, counter_cache = replies_count)]
    SpecialReply, SpecialTopic, WhichTopic
}

// ---- people, cars ----------------------------------------------------------------------------

/// `Person`: `has_many :cars`, `has_many :friends_too, foreign_key: "friend_id", class_name:
/// "Friendship"`.
#[model(table_name = "people")]
#[has_many(cars: Car, foreign_key = person_id, dependent = delete, counter_cache = cars_count)]
#[has_many(friends_too: Friendship, foreign_key = friend_id, counter_cache = friends_too_count)]
pub struct Person {
    pub id: Id<Person>,
    pub first_name: String,
    #[column(default)]
    pub friends_too_count: Option<i32>,
    #[column(default)]
    pub cars_count: Option<i32>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(Person);

/// `Friendship`: `belongs_to :friend_too, foreign_key: "friend_id", class_name: "Person",
/// counter_cache: :friends_too_count`.
#[model(table_name = "friendships")]
#[belongs_to(friend_too: Person, foreign_key = friend_id, counter_cache = friends_too_count)]
pub struct Friendship {
    pub id: Id<Friendship>,
    pub friend_id: Option<Id<Person>>,
    pub follower_id: Option<i32>,
}
crate::ser_model!(Friendship);

/// `Car`: `belongs_to :person, counter_cache: true`, `has_many :engines`, `has_many :tires,
/// counter_cache: :custom_tires_count`.
#[model(table_name = "cars")]
#[belongs_to(person: Person, counter_cache = cars_count)]
#[has_many(engines: Engine, foreign_key = car_id, counter_cache = engines_count)]
#[has_many(tires: Tire, foreign_key = car_id, counter_cache = custom_tires_count)]
pub struct Car {
    pub id: Id<Car>,
    pub person_id: Option<Id<Person>>,
    pub name: Option<String>,
    pub engines_count: Option<i32>,
    #[column(default)]
    pub wheels_count: i32,
    pub bulbs_count: Option<i32>,
    pub custom_tires_count: Option<i32>,
    #[lock_version]
    pub lock_version: i32,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(Car);

/// `Engine`: `belongs_to :my_car, class_name: "Car", foreign_key: "car_id", counter_cache:
/// :engines_count`.
#[model(table_name = "engines")]
#[belongs_to(my_car: Car, foreign_key = car_id, counter_cache = engines_count)]
pub struct Engine {
    pub id: Id<Engine>,
    pub car_id: Option<Id<Car>>,
}
crate::ser_model!(Engine);

/// `Tire`: `belongs_to :car, counter_cache: { active: true, column: :custom_tires_count }`.
#[model(table_name = "tires")]
#[belongs_to(car: Car, counter_cache = custom_tires_count)]
pub struct Tire {
    pub id: Id<Tire>,
    pub car_id: Option<Id<Car>>,
}
crate::ser_model!(Tire);

// ---- dogs ------------------------------------------------------------------------------------

/// `DogLover`: `has_many :trained_dogs, foreign_key: :trainer_id, dependent: :destroy`,
/// `:bred_dogs, foreign_key: :breeder_id`.
#[model(table_name = "dog_lovers")]
#[has_many(trained_dogs: Dog, foreign_key = trainer_id, dependent = delete, counter_cache = trained_dogs_count)]
#[has_many(bred_dogs: Dog, foreign_key = breeder_id, counter_cache = bred_dogs_count)]
pub struct DogLover {
    pub id: Id<DogLover>,
    #[column(default)]
    pub trained_dogs_count: Option<i32>,
    #[column(default)]
    pub bred_dogs_count: Option<i32>,
    #[column(default)]
    pub dogs_count: Option<i32>,
}
crate::ser_model!(DogLover);

/// `Dog`: three `belongs_to :.., class_name: "DogLover"` with their own counters.
#[model(table_name = "dogs")]
#[belongs_to(breeder: DogLover, foreign_key = breeder_id, counter_cache = bred_dogs_count)]
#[belongs_to(trainer: DogLover, foreign_key = trainer_id, counter_cache = trained_dogs_count)]
#[belongs_to(doglover: DogLover, foreign_key = dog_lover_id, counter_cache = dogs_count)]
pub struct Dog {
    pub id: Id<Dog>,
    pub trainer_id: Option<Id<DogLover>>,
    pub breeder_id: Option<Id<DogLover>>,
    pub dog_lover_id: Option<Id<DogLover>>,
}
crate::ser_model!(Dog);

// ---- categories, subscribers -----------------------------------------------------------------

/// `Category`: `has_many :categorizations`.
#[model(table_name = "categories")]
#[has_many(categorizations: Categorization, foreign_key = category_id, counter_cache = categorizations_count)]
pub struct Category {
    pub id: Id<Category>,
    pub name: String,
    pub categorizations_count: Option<i32>,
}
crate::ser_model!(Category);

/// `Categorization`: `belongs_to :category, counter_cache: true`.
#[model(table_name = "categorizations")]
#[belongs_to(category: Category, counter_cache = categorizations_count)]
pub struct Categorization {
    pub id: Id<Categorization>,
    pub category_id: Option<Id<Category>>,
}
crate::ser_model!(Categorization);

/// `Subscriber` (keyed on `nick`): `has_many :subscriptions`, `has_many :books, through:
/// :subscriptions`.
#[model(table_name = "subscribers")]
#[has_many(books: Book, through = subscriptions, source = book, counter_cache = books_count)]
#[has_many(subscriptions: Subscription, foreign_key = subscriber_id)]
pub struct Subscriber {
    #[primary_key]
    pub nick: String,
    pub name: Option<String>,
    #[column(default)]
    pub books_count: i32,
}
crate::ser_model!(Subscriber);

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

/// `Book`.
#[model(table_name = "books")]
pub struct Book {
    pub id: Id<Book>,
    pub name: Option<String>,
}
crate::ser_model!(Book);

// ---- inheritance rows --------------------------------------------------------------------------

use super::t2::{Company, VegetableKind};

/// `Account`: `belongs_to :firm, class_name: "Company"`.
#[model(table_name = "accounts")]
#[belongs_to(firm: Company, foreign_key = firm_id)]
pub struct Account {
    pub id: Id<Account>,
    pub firm_id: Option<Id<Company>>,
    pub credit_limit: Option<i32>,
}
crate::ser_model!(Account);

/// `RedCabbage < GreenCabbage`: `belongs_to :seller, class_name: "Company"`.
#[model(table_name = "vegetables", sti(column = custom_type, kinds = [VegetableKind::RedCabbage]))]
#[belongs_to(seller: Company, foreign_key = seller_id)]
pub struct RedCabbage {
    pub id: Id<RedCabbage>,
    pub name: Option<String>,
    pub seller_id: Option<Id<Company>>,
    pub custom_type: VegetableKind,
}
crate::ser_model!(RedCabbage);

/// `SpecialSubscriber < Subscriber`: the table has no `type` column, so it is a second model
/// over `subscribers`, keyed on `nick` like its parent.
#[model(table_name = "subscribers")]
pub struct SpecialSubscriber {
    #[primary_key]
    pub nick: String,
    pub name: Option<String>,
    #[column(default)]
    pub books_count: i32,
}
crate::ser_model!(SpecialSubscriber);

/// `Shop::Product::Type` (`product_types`): `has_many :products`.
#[model(table_name = "product_types")]
pub struct ProductType {
    pub id: Id<ProductType>,
    pub name: Option<String>,
}
crate::ser_model!(ProductType);

/// `Shop::Product`: `belongs_to :type`; `type` is the association, not an STI column.
#[model(table_name = "products")]
#[belongs_to(type_: ProductType, foreign_key = type_id)]
pub struct ShopProduct {
    pub id: Id<ShopProduct>,
    pub type_id: Option<Id<ProductType>>,
    pub name: Option<String>,
}
crate::ser_model!(ShopProduct);
