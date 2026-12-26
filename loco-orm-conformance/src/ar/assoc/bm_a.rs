//! Unit BM (D255) models, batch a: `base_test.rb`.
#![allow(unused_imports, missing_docs)]
use loco_orm::prelude::*;

/// A table with a column whose name holds the quote character (`conn.quote_column_name
/// "foo\"bar"`); only its rendered SQL is read.
#[model(table_name = "quote_probes")]
pub struct QuoteProbe {
    pub id: Id<QuoteProbe>,
    #[column(name = "foo\"bar")]
    pub foo_bar: Option<String>,
}

/// `edges`: a table with no primary key (`BmaEdge.primary_key` is `nil`).
#[model(table_name = "edges", primary_key = none)]
pub struct BmaEdge {
    pub source_id: i32,
    pub sink_id: i32,
}
crate::ser_model!(BmaEdge);

/// `Subscriber` (`self.primary_key = "nick"`).
#[model(table_name = "subscribers")]
pub struct BmSubscriber {
    #[primary_key]
    pub nick: String,
    pub name: Option<String>,
    #[column(name = "id")]
    pub id_: Option<i32>,
    #[column(default)]
    pub books_count: i32,
    #[column(default)]
    pub update_count: i32,
}
crate::ser_model!(BmSubscriber);

/// `NonExistentTable < ActiveRecord::Base`: no table behind it.
#[model(table_name = "non_existent_tables")]
pub struct NonExistentTable {
    pub id: Id<NonExistentTable>,
}

// ---- table names guessed from the class name (`GUESSED_CLASSES`) -----------------------------
// No `table =`: the name comes from the struct, as Rails guesses it from the class. A namespaced
// Rails class (`CreditCard::PinNumber`) is a struct named for the whole path.

#[model]
pub struct Smarts {
    pub id: Id<Smarts>,
}

#[model]
pub struct CreditCard {
    pub id: Id<CreditCard>,
}

#[model]
pub struct CreditCardPinNumber {
    pub id: Id<CreditCardPinNumber>,
}

#[model]
pub struct CreditCardPinNumberCvvCode {
    pub id: Id<CreditCardPinNumberCvvCode>,
}

/// `CreditCard::SubPinNumber < PinNumber`: a single-table subclass reads its parent's table, which
/// loco-orm's STI models spell out.
#[model(table_name = "credit_card_pin_numbers")]
pub struct CreditCardSubPinNumber {
    pub id: Id<CreditCardSubPinNumber>,
}

/// `CreditCard::Brand < Category`.
#[model(table_name = "categories")]
pub struct CreditCardBrand {
    pub id: Id<CreditCardBrand>,
}

#[model]
pub struct MasterCreditCard {
    pub id: Id<MasterCreditCard>,
}

/// `Photo < SecondAbstractClass`: the abstract parents contribute no table name.
#[model]
pub struct Photo {
    pub id: Id<Photo>,
}

/// `PostRecord`, whose `model_name` is "Post": the table follows the model's name.
pub mod post_record {
    use loco_orm::prelude::*;

    #[model]
    pub struct Post {
        pub id: Id<Post>,
    }
}

// ---- table-name settings (D395): `table_name_prefix`, `table_name_suffix`, `pluralize_table_names` ----

/// `pluralize_table_names = false` on the whole hierarchy.
pub mod tn_singular {
    use loco_orm::prelude::*;

    #[model(singular)]
    pub struct Category {
        pub id: Id<Category>,
    }

    #[model(singular)]
    pub struct Smarts {
        pub id: Id<Smarts>,
    }

    #[model(singular)]
    pub struct CreditCard {
        pub id: Id<CreditCard>,
    }

    #[model(singular)]
    pub struct CreditCardPinNumber {
        pub id: Id<CreditCardPinNumber>,
    }

    /// `CreditCard::SubPinNumber < PinNumber`.
    #[model(table_name = "credit_card_pin_number")]
    pub struct CreditCardSubPinNumber {
        pub id: Id<CreditCardSubPinNumber>,
    }

    /// `CreditCard::Brand < Category`.
    #[model(table_name = "category")]
    pub struct CreditCardBrand {
        pub id: Id<CreditCardBrand>,
    }

    #[model(singular)]
    pub struct CreditCardPinNumberCvvCode {
        pub id: Id<CreditCardPinNumberCvvCode>,
    }

    #[model(singular)]
    pub struct MasterCreditCard {
        pub id: Id<MasterCreditCard>,
    }

    #[model(singular)]
    pub struct Post {
        pub id: Id<Post>,
    }
}

/// `table_name_prefix = "test_"`.
pub mod tn_prefix {
    use loco_orm::prelude::*;

    #[model(table_prefix = "test_")]
    pub struct Category {
        pub id: Id<Category>,
    }
}

/// `table_name_prefix = "test_"` and `table_name_suffix = "_test"`.
pub mod tn_prefix_suffix {
    use loco_orm::prelude::*;

    #[model(table_prefix = "test_", table_suffix = "_test")]
    pub struct Category {
        pub id: Id<Category>,
    }
}

/// `table_name_suffix = "_test"`.
pub mod tn_suffix {
    use loco_orm::prelude::*;

    #[model(table_suffix = "_test")]
    pub struct Category {
        pub id: Id<Category>,
    }
}

/// Singular names with a prefix.
pub mod tn_singular_prefix {
    use loco_orm::prelude::*;

    #[model(singular, table_prefix = "test_")]
    pub struct Category {
        pub id: Id<Category>,
    }
}

/// Singular names with a prefix and a suffix.
pub mod tn_singular_prefix_suffix {
    use loco_orm::prelude::*;

    #[model(singular, table_prefix = "test_", table_suffix = "_test")]
    pub struct Category {
        pub id: Id<Category>,
    }
}

/// Singular names with a suffix.
pub mod tn_singular_suffix {
    use loco_orm::prelude::*;

    #[model(singular, table_suffix = "_test")]
    pub struct Category {
        pub id: Id<Category>,
    }
}

/// `CreditCard.table_name_prefix = "test_"`.
pub mod tn_credit_card_prefix {
    use loco_orm::prelude::*;

    #[model(table_prefix = "test_")]
    pub struct CreditCard {
        pub id: Id<CreditCard>,
    }
}

/// `CreditCard` with a prefix and a suffix.
pub mod tn_credit_card_prefix_suffix {
    use loco_orm::prelude::*;

    #[model(table_prefix = "test_", table_suffix = "_test")]
    pub struct CreditCard {
        pub id: Id<CreditCard>,
    }
}

/// `CreditCard` with a suffix.
pub mod tn_credit_card_suffix {
    use loco_orm::prelude::*;

    #[model(table_suffix = "_test")]
    pub struct CreditCard {
        pub id: Id<CreditCard>,
    }
}

// ---- cars and bulbs -------------------------------------------------------------------------

/// `Car`: `has_many :bulbs`.
#[model(table_name = "cars")]
#[has_many(bulbs: BmBulb, foreign_key = car_id)]
pub struct BmCar {
    pub id: Id<BmCar>,
    pub name: Option<String>,
    pub engines_count: Option<i32>,
    pub bulbs_count: Option<i32>,
    #[column(default)]
    pub wheels_count: i32,
    #[column(default)]
    pub lock_version: i32,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(BmCar);

fn defaulty(q: Query<BmBulb>) -> Query<BmBulb> {
    q.filter(BmBulb::name.eq("defaulty"))
}

/// `Bulb`: `default_scope { where(name: "defaulty") }`.
#[model(table_name = "bulbs", default_scope = defaulty)]
#[belongs_to(car: BmCar)]
pub struct BmBulb {
    #[column(name = "ID")]
    pub id: Id<BmBulb>,
    pub car_id: Option<Id<BmCar>>,
    pub name: Option<String>,
    #[column(default)]
    pub frickinawesome: Option<bool>,
    pub color: Option<String>,
}
impl crate::ser::Ser for BmBulb {
    fn ser(&self) -> serde_json::Value {
        let mut v = crate::ser::record(self);
        v["__record"] = serde_json::json!("Bulb");
        v
    }
}

/// `CustomBulb < Bulb`: `after_initialize { self.frickinawesome = true if name == "Dude" }`. A
/// model has no instance to initialise, so the default is filled as the row is created.
#[model(table_name = "bulbs", callbacks)]
pub struct BmCustomBulb {
    #[column(name = "ID")]
    pub id: Id<BmCustomBulb>,
    pub car_id: Option<i64>,
    pub name: Option<String>,
    #[column(default)]
    pub frickinawesome: Option<bool>,
    pub color: Option<String>,
}
crate::ser_model!(BmCustomBulb);

impl Callbacks for BmCustomBulb {
    fn before_create(new: &mut Draft<'_, Self>) -> Result<()> {
        if new.get(Self::name).as_deref() == Some("Dude") {
            new.set(Self::frickinawesome, true);
        }
        Ok(())
    }
}

// ---- pets (time zone aware attributes) ------------------------------------------------------

/// `Pet`: `self.primary_key = :pet_id`, timestamps managed.
#[model(table_name = "pets")]
pub struct BmPet {
    #[primary_key]
    pub pet_id: i64,
    pub name: Option<String>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(BmPet);

// ---- developers (`ignored_columns = %w(first_name last_name)`) --------------------------------

/// `developers.salary` defaults to 70000 in the schema.
#[must_use]
pub const fn developer_salary() -> i32 {
    70_000
}

/// `Developer`: `first_name` is an ignored column, so the model does not declare it.
#[model(table_name = "developers", ignored_columns = ["first_name", "last_name"])]
#[has_and_belongs_to_many(
    shared_computers: BmComputer,
    join_table = "computers_developers",
    foreign_key = "developer_id",
    association_foreign_key = "computer_id"
)]
pub struct BmDeveloper {
    pub id: Id<BmDeveloper>,
    pub name: Option<String>,
    #[column(default, initial = developer_salary)]
    pub salary: Option<i32>,
    pub firm_id: Option<i64>,
    pub mentor_id: Option<i32>,
    pub legacy_created_at: Option<NaiveDateTime>,
    pub legacy_updated_at: Option<NaiveDateTime>,
    pub legacy_created_on: Option<NaiveDateTime>,
    pub legacy_updated_on: Option<NaiveDateTime>,
}
/// A `Developer` as Rails records it: the ignored `last_name` reads as `nil`.
impl crate::ser::Ser for BmDeveloper {
    fn ser(&self) -> serde_json::Value {
        let mut v = crate::ser::record(self);
        v["__record"] = serde_json::json!("Developer");
        v["attributes"]["last_name"] = serde_json::Value::Null;
        v
    }
}

/// A `companies` row as Rails records a `Company`: the `metadata` attribute the model declares
/// over no column reads as `nil`.
pub struct BmaCompanyRow<'a>(pub &'a crate::models::Company);

impl crate::ser::Ser for BmaCompanyRow<'_> {
    fn ser(&self) -> serde_json::Value {
        let mut v = crate::ser::record(self.0);
        v["attributes"]["metadata"] = serde_json::Value::Null;
        v
    }
}

// ---- weirds ----------------------------------------------------------------------------------

/// `Weird`: column names that are not identifiers (`a$b`, `なまえ`, the keyword `from`).
#[model(table_name = "weirds")]
pub struct BmWeird {
    pub id: Id<BmWeird>,
    #[column(name = "a$b")]
    pub a_b: Option<String>,
    #[column(name = "なまえ")]
    pub namae: Option<String>,
    pub from: Option<String>,
}
crate::ser_model!(BmWeird);

// ---- attr_readonly :title ---------------------------------------------------------------------

/// `ReadonlyTitlePost < Post`: `attr_readonly :title`.
#[model(table_name = "posts")]
pub struct ReadonlyTitlePost {
    pub id: Id<ReadonlyTitlePost>,
    #[column(readonly)]
    pub title: String,
    pub body: String,
}
crate::ser_model!(ReadonlyTitlePost);

/// `ReadonlyTitlePostWithAbstractParent < ReadonlyTitleAbstractPost`: the readonly column is
/// declared on the abstract parent; the model lists it itself.
#[model(table_name = "posts")]
pub struct ReadonlyTitlePostWithAbstractParent {
    pub id: Id<ReadonlyTitlePostWithAbstractParent>,
    pub author_id: Option<i64>,
    #[column(readonly)]
    pub title: String,
    pub body: Option<String>,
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
    pub deleted_at: Option<chrono::NaiveDateTime>,
}
crate::ser_model!(ReadonlyTitlePostWithAbstractParent);

/// `Computer`.
#[model(table_name = "computers")]
pub struct BmComputer {
    pub id: Id<BmComputer>,
    pub system: Option<String>,
    pub developer: i32,
    #[column(name = "extendedWarranty")]
    pub extended_warranty: i32,
    pub timezone: Option<i32>,
    #[timestamp(none)]
    pub created_at: NaiveDateTime,
    #[timestamp(none)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(BmComputer);

/// `OnlyColumnsDeveloper`: `self.only_columns = %w[name salary firm_id mentor_id]`.
#[model(table_name = "developers")]
pub struct BmOnlyColumnsDeveloper {
    pub id: Id<BmOnlyColumnsDeveloper>,
    pub name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
    pub firm_id: Option<i64>,
    pub mentor_id: Option<i32>,
}
crate::ser_model!(BmOnlyColumnsDeveloper);

/// `computers_developers`: the join table of `Developer#shared_computers`.
#[model(table_name = "computers_developers", primary_key = none)]
pub struct BmaComputersDeveloper {
    pub computer_id: Option<i64>,
    pub developer_id: Option<i64>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
