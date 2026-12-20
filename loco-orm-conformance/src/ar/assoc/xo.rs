//! Unit XO: the "foxy fixtures" models of `fixtures_test.rb` (`FoxyFixturesTest`, lines 1300 to
//! 1500): `parrots`, `pirates`, `treasures`, `ships`, `mateys`, with Rails' own YAML
//! (`tests/fixture_files/`). `LiveParrot` is the `parrots` row Rails builds through STI
//! (`parrot_sti_class`); the polymorphic `looter` of a treasure is `Pirate` or `Parrot`.
#![allow(missing_docs)]

use crate::ser::Ser;
use loco_orm::prelude::*;
use serde_json::{json, Value};

/// `Parrot.breed` (`parrot.rb`: `enum :breed, { african: 0, australian: 1 }`).
#[db_enum(int)]
pub enum Breed {
    African = 0,
    Australian = 1,
}

impl Breed {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::African => "african",
            Self::Australian => "australian",
        }
    }
}

impl Ser for Breed {
    fn ser(&self) -> Value {
        json!(self.name())
    }
}

/// `LiveParrot < Parrot`: `has_and_belongs_to_many :treasures`, `:pirates`.
#[model(table_name = "parrots")]
#[has_and_belongs_to_many(treasures: TreasureRow, join_table = "parrots_treasures", foreign_key = "parrot_id", association_foreign_key = "treasure_id")]
#[has_and_belongs_to_many(pirates: Pirate, join_table = "parrots_pirates", foreign_key = "parrot_id", association_foreign_key = "pirate_id")]
#[belongs_to(killer: Pirate, foreign_key = killer_id)]
pub struct LiveParrot {
    pub id: Id<LiveParrot>,
    pub name: Option<String>,
    pub breed: Option<Breed>,
    pub color: Option<String>,
    pub parrot_sti_class: Option<String>,
    pub killer_id: Option<Id<Pirate>>,
    #[column(default)]
    pub updated_count: Option<i32>,
    #[column(default)]
    pub integer: Option<i32>,
    #[timestamp(created)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(created)]
    pub created_on: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_on: Option<NaiveDateTime>,
    /// `attribute :cancel_save_from_callback` (`parrot.rb`): virtual, `nil` until assigned.
    #[transient]
    pub cancel_save_from_callback: Option<bool>,
}

impl Ser for LiveParrot {
    fn ser(&self) -> Value {
        let mut v = crate::ser::record(self);
        v["attributes"]["cancel_save_from_callback"] = json!(self.cancel_save_from_callback);
        v
    }
}

/// `Pirate`: `belongs_to :parrot`, `has_and_belongs_to_many :parrots`.
#[model(table_name = "pirates")]
#[belongs_to(parrot: LiveParrot, foreign_key = parrot_id)]
#[has_and_belongs_to_many(parrots: LiveParrot, join_table = "parrots_pirates", foreign_key = "pirate_id", association_foreign_key = "parrot_id")]
pub struct Pirate {
    pub id: Id<Pirate>,
    pub catchphrase: Option<String>,
    pub parrot_id: Option<Id<LiveParrot>>,
    pub non_validated_parrot_id: Option<i64>,
    #[timestamp(created)]
    pub created_on: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(Pirate);

/// `Treasure`: `belongs_to :looter, polymorphic: true`, `has_and_belongs_to_many :parrots`.
///
/// A treasure with no looter is not read through this model (an optional `#[polymorphic]` is not
/// built), only inserted by the fixtures.
#[model(table_name = "treasures")]
pub struct Treasure {
    pub id: Id<Treasure>,
    pub name: Option<String>,
    #[polymorphic(Pirate, LiveParrot = "Parrot")]
    pub looter: TreasureLooter,
}
crate::ser_model!(Treasure);

/// The `treasures` table read as plain columns (a treasure with no looter has a NULL morph).
#[model(table_name = "treasures")]
pub struct TreasureRow {
    pub id: Id<TreasureRow>,
    pub name: Option<String>,
    pub looter_type: Option<String>,
    pub looter_id: Option<i64>,
}
crate::ser_model!(TreasureRow);

/// `Ship` (`ship.rb`: `self.record_timestamps = false`).
#[model(table_name = "ships", record_timestamps = false)]
#[belongs_to(pirate: Pirate, foreign_key = pirate_id)]
pub struct Ship {
    pub id: Id<Ship>,
    pub name: Option<String>,
    pub pirate_id: Option<Id<Pirate>>,
    pub developer_id: Option<i64>,
    pub update_only_pirate_id: Option<i64>,
    #[column(default)]
    pub treasures_count: Option<i32>,
    #[timestamp(created)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(created)]
    pub created_on: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(Ship);

/// `Matey`: a table with no primary key (`pirate_id`, `target_id`, `weight`).
#[model(table_name = "mateys", primary_key = none)]
pub struct Matey {
    pub pirate_id: Option<i64>,
    pub target_id: Option<i64>,
    pub weight: Option<i32>,
}
crate::ser_model!(Matey);

/// `Developer` (`developer.rb`): `has_and_belongs_to_many :shared_computers, class_name:
/// "Computer"`; `alias_attribute :created_at, :legacy_created_at` is spelled out in the tests.
#[model(table_name = "developers")]
#[has_and_belongs_to_many(shared_computers: Computer, join_table = "computers_developers", foreign_key = "developer_id", association_foreign_key = "computer_id")]
pub struct Developer {
    pub id: Id<Developer>,
    pub name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
    pub firm_id: Option<i64>,
    pub mentor_id: Option<i64>,
    #[timestamp(created)]
    pub legacy_created_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub legacy_updated_at: Option<NaiveDateTime>,
    #[timestamp(created)]
    pub legacy_created_on: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub legacy_updated_on: Option<NaiveDateTime>,
    /// `attribute :last_name` (`developer.rb:104`): virtual, `nil` until assigned.
    #[transient]
    pub last_name: Option<String>,
}

impl Ser for Developer {
    fn ser(&self) -> Value {
        let mut v = crate::ser::record(self);
        v["attributes"]["last_name"] = json!(self.last_name);
        v
    }
}

/// `Computer` (`computer.rb`): `belongs_to :developer, foreign_key: "developer"`, a relation
/// named like its own column, so the column is read directly.
#[model(table_name = "computers")]
#[has_and_belongs_to_many(developers: Developer, join_table = "computers_developers", foreign_key = "computer_id", association_foreign_key = "developer_id")]
pub struct Computer {
    pub id: Id<Computer>,
    pub system: Option<String>,
    pub developer: i64,
    #[column(name = "extendedWarranty")]
    pub extended_warranty: i64,
    pub timezone: Option<i64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
crate::ser_model!(Computer);

/// The `computers_developers` join table, which has timestamps and no key.
#[model(table_name = "computers_developers", primary_key = none)]
pub struct ComputersDeveloper {
    pub computer_id: Option<i64>,
    pub developer_id: Option<i64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
crate::ser_model!(ComputersDeveloper);

/// `Doubloon < AbstractDoubloon`: `belongs_to :pirate` is declared on the abstract base class.
#[model(table_name = "doubloons")]
#[belongs_to(pirate: Pirate, foreign_key = pirate_id)]
pub struct Doubloon {
    pub id: Id<Doubloon>,
    pub pirate_id: Option<Id<Pirate>>,
    pub weight: Option<i32>,
}
crate::ser_model!(Doubloon);

/// `Essay` (`essay.rb`), the target of `Author#owned_essay` by its `name`.
#[model(table_name = "essays")]
pub struct Essay {
    pub id: Id<Essay>,
    pub name: Option<String>,
}
crate::ser_model!(Essay);

/// `Author`: `belongs_to :owned_essay, primary_key: :name, class_name: "Essay"`.
#[model(table_name = "authors")]
#[belongs_to(owned_essay: Essay, foreign_key = owned_essay_id, primary_key = name)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
    pub owned_essay_id: Option<String>,
}
crate::ser_model!(Author);

/// `Admin::ClassNameThatDoesNotFollowCONVENTIONS1` (`self.table_name = "randomly_named_table2"`).
#[model(table_name = "randomly_named_table2")]
pub struct RandomlyNamed {
    pub id: Id<RandomlyNamed>,
    pub some_attribute: Option<String>,
    pub another_attribute: Option<i32>,
}
crate::ser_model!(RandomlyNamed);

/// `Book.language` (`book.rb`: `enum :language, [:english, :spanish, :french], prefix: :in`).
#[db_enum(int)]
pub enum Language {
    English = 0,
    Spanish = 1,
    French = 2,
}

impl Ser for Language {
    fn ser(&self) -> Value {
        json!(match self {
            Self::English => "english",
            Self::Spanish => "spanish",
            Self::French => "french",
        })
    }
}

macro_rules! name_enum {
    ($(#[$m:meta])* $name:ident { $($v:ident = $n:tt => $text:literal),+ $(,)? }) => {
        $(#[$m])*
        #[db_enum(int)]
        pub enum $name { $($v = $n),+ }

        impl Ser for $name {
            fn ser(&self) -> Value {
                json!(match self { $(Self::$v => $text),+ })
            }
        }
    };
}

name_enum!(
    /// `Book.author_visibility` / `illustrator_visibility` (`enum :x, [:visible, :invisible]`).
    Visibility { Visible = 0 => "visible", Invisible = 1 => "invisible" }
);
name_enum!(
    /// `Book.font_size` (`enum :font_size, [:small, :medium, :large]`).
    FontSize { Small = 0 => "small", Medium = 1 => "medium", Large = 2 => "large" }
);
name_enum!(
    /// `Book.difficulty` (`enum :difficulty, [:easy, :medium, :hard]`).
    Difficulty { Easy = 0 => "easy", Medium = 1 => "medium", Hard = 2 => "hard" }
);

/// The `books` table with the enums `other_books.yml` and `books.yml` name.
#[model(table_name = "books")]
pub struct Book {
    pub id: Id<Book>,
    pub author_id: Option<i64>,
    pub name: Option<String>,
    pub format: Option<String>,
    pub status: Option<crate::int_enums::BookStatus>,
    pub last_read: Option<crate::int_enums::LastRead>,
    pub language: Option<Language>,
    pub author_visibility: Option<Visibility>,
    pub illustrator_visibility: Option<Visibility>,
    pub font_size: Option<FontSize>,
    pub difficulty: Option<Difficulty>,
    pub boolean_status: Option<bool>,
    pub cover: Option<String>,
}
crate::ser_model!(Book);

pub mod cpk {
    //! `Cpk::*` models: the struct names match the `model_class:` the YAML names.
    #![allow(missing_docs)]
    use loco_orm::prelude::*;

    // ---- `CompositePkFixturesTest` (`fixtures_test.rb:1778`) ----------------------------------

    /// `Order`: keyed by `(shop_id, id)`.
    #[model(table_name = "cpk_orders", primary_key = (shop_id, id))]
    pub struct Order {
        pub shop_id: i64,
        pub id: i64,
        pub status: Option<String>,
        #[column(default)]
        pub books_count: Option<i32>,
        #[timestamp(created)]
        pub created_at: NaiveDateTime,
        #[timestamp(updated)]
        pub updated_at: NaiveDateTime,
    }
    crate::ser_model!(Order);

    /// `Cpk::Author`.
    #[model(table_name = "cpk_authors")]
    pub struct Author {
        #[primary_key]
        pub id: i64,
        pub name: Option<String>,
    }
    crate::ser_model!(Author);

    /// `Cpk::Book`: keyed by `(author_id, id)`; `belongs_to :author`, `belongs_to :order` over
    /// `[:shop_id, :order_id]`.
    #[model(table_name = "cpk_books", primary_key = (author_id, id))]
    #[belongs_to(author: Author, foreign_key = author_id)]
    #[belongs_to(order: Order, foreign_key = (shop_id, order_id))]
    pub struct Book {
        pub author_id: i64,
        pub id: i64,
        pub title: Option<String>,
        pub revision: Option<i32>,
        pub order_id: Option<i64>,
        pub shop_id: Option<i64>,
    }
    crate::ser_model!(Book);

    /// `Cpk::Review`: `belongs_to :book, foreign_key: [:author_id, :number]`.
    #[model(table_name = "cpk_reviews")]
    #[belongs_to(book: Book, foreign_key = (author_id, number))]
    pub struct Review {
        pub id: Id<Review>,
        pub author_id: Option<i64>,
        pub number: Option<i64>,
        pub rating: Option<i32>,
        pub comment: Option<String>,
    }
    crate::ser_model!(Review);

    /// `Cpk::OrderAgreement`: `belongs_to :order, primary_key: :id`.
    #[model(table_name = "cpk_order_agreements")]
    #[belongs_to(order: Order, foreign_key = order_id, primary_key = id)]
    pub struct OrderAgreement {
        pub id: Id<OrderAgreement>,
        pub order_id: Option<i64>,
        pub signature: Option<String>,
    }
    crate::ser_model!(OrderAgreement);
}
