//! Unit I3 (D186): models of the `insert_all_test` remainder.
//!
//! - `BookI3` is `books` read through a `belongs_to :author` / `has_many :books` pair
//!   (`author.books.insert_all!`), with the string columns the rows write.
//! - `JsonBook` is `Book` with `serialize :name, coder: JSON` (the JSON text of the array).
//! - `ReadonlyNameBook` is `attr_readonly :name`.
//! - `ShipOff` is `Ship` with `Ship.record_timestamps = false`; `StampedShip` (p1) is the same
//!   table with the default.
//! - `StampedDeveloper` is `Developer` whose timestamps are the `legacy_*` columns Rails
//!   aliases (`alias_attribute :created_at, :legacy_created_at`).
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `Author` (`author.rb`): `has_many :books`.
#[model(table_name = "authors")]
#[has_many(books: BookI3, foreign_key = author_id)]
pub struct AuthorI3 {
    pub id: Id<AuthorI3>,
    pub name: String,
}
crate::ser_model!(AuthorI3);

/// `Book` with the columns `author.books.insert_all!` writes.
#[model(table_name = "books")]
pub struct BookI3 {
    pub id: Id<BookI3, i32>,
    pub author_id: Option<Id<AuthorI3>>,
    pub name: Option<String>,
    pub isbn: Option<String>,
    pub format: Option<String>,
}
crate::ser_model!(BookI3);

/// `Book` whose `name` is serialised as JSON (`serialize :name, coder: JSON`): the column holds the
/// JSON text, which the port writes and reads itself (a `Json<T>` column is `jsonb` on PostgreSQL).
#[model(table_name = "books")]
pub struct JsonBook {
    pub id: Id<JsonBook, i32>,
    pub name: Option<String>,
}
crate::ser_model!(JsonBook);

/// `ReadonlyNameBook` (`book.rb`): `attr_readonly :name`.
#[model(table_name = "books")]
pub struct ReadonlyNameBook {
    pub id: Id<ReadonlyNameBook, i32>,
    #[column(readonly)]
    pub name: Option<String>,
}
crate::ser_model!(ReadonlyNameBook);

/// `Ship` with `Ship.record_timestamps = false`: the stamps stay out unless a write asks.
#[model(table_name = "ships", record_timestamps = false)]
pub struct ShipOff {
    pub id: Id<ShipOff>,
    pub name: Option<String>,
    #[timestamp(created)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(created)]
    pub created_on: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(ShipOff);

/// `Developer` with `created_at`, `created_on`, `updated_at` and `updated_on` aliased to the
/// `legacy_*` columns.
#[model(
    table_name = "developers",
    alias_attribute(
        created_at = "legacy_created_at",
        created_on = "legacy_created_on",
        updated_at = "legacy_updated_at",
        updated_on = "legacy_updated_on"
    )
)]
pub struct StampedDeveloper {
    pub id: Id<StampedDeveloper>,
    pub name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
    #[timestamp(created)]
    pub legacy_created_at: Option<NaiveDateTime>,
    #[timestamp(created)]
    pub legacy_created_on: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub legacy_updated_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub legacy_updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(StampedDeveloper);

/// `Customer` and `Order` of the shared-target autosave rows: the full `customers` columns, so
/// the whole record compares with Rails' `assert_equal customer, order.billing`.
pub mod shared {
    use loco_orm::prelude::*;

    /// `Customer` (`customer.rb`), the columns Rails records.
    #[model(table_name = "customers")]
    pub struct Customer {
        pub id: Id<Customer>,
        pub name: Option<String>,
        #[column(default)]
        pub balance: Option<i32>,
        pub address_street: Option<String>,
        pub address_city: Option<String>,
        pub address_country: Option<String>,
        pub gps_location: Option<String>,
    }
    crate::ser_model!(Customer);

    /// `Order`: `belongs_to :billing` and `:shipping`, both a `Customer`.
    #[model(table_name = "orders")]
    #[belongs_to(billing: Customer, foreign_key = billing_customer_id)]
    #[belongs_to(shipping: Customer, foreign_key = shipping_customer_id)]
    pub struct Order {
        pub id: Id<Order>,
        pub billing_customer_id: Option<Id<Customer>>,
        pub shipping_customer_id: Option<Id<Customer>>,
    }
    crate::ser_model!(Order);
}

/// `DrinkDesigner` / `ChefWithPolymorphicInverseOf` (`chef.rb`, `drink_designer.rb`): a chef's
/// `employable` is polymorphic with `inverse_of: :chef`, and the chef counts its callbacks.
pub mod chef {
    use std::sync::atomic::{AtomicU32, Ordering};

    use loco_orm::prelude::*;

    /// The six `*_callbacks_counter` readers of a chef: `before_validation`, `before_create`,
    /// `before_save`, `after_validation`, `after_create`, `after_save`.
    pub static CHEF: [AtomicU32; 6] = [
        AtomicU32::new(0),
        AtomicU32::new(0),
        AtomicU32::new(0),
        AtomicU32::new(0),
        AtomicU32::new(0),
        AtomicU32::new(0),
    ];

    /// Take and reset the six counters.
    #[must_use]
    pub fn take_chef() -> [u32; 6] {
        std::array::from_fn(|i| CHEF[i].swap(0, Ordering::SeqCst))
    }

    fn bump(i: usize) {
        CHEF[i].fetch_add(1, Ordering::SeqCst);
    }

    /// `DrinkDesigner`: `has_one :chef, as: :employable` (autosaved as a nested attribute).
    #[model(table_name = "drink_designers")]
    #[has_one(chef: PolyChef, as = employable, autosave)]
    pub struct PolyDesigner {
        pub id: Id<PolyDesigner>,
        pub name: Option<String>,
    }
    crate::ser_model!(PolyDesigner);

    /// `ChefWithPolymorphicInverseOf`.
    #[model(table_name = "chefs", callbacks)]
    pub struct PolyChef {
        pub id: Id<PolyChef>,
        #[polymorphic(PolyDesigner)]
        pub employable: PolyChefEmployable,
        #[timestamp(created)]
        pub created_at: NaiveDateTime,
        #[timestamp(updated)]
        pub updated_at: NaiveDateTime,
    }
    crate::ser_model!(PolyChef);

    impl Callbacks for PolyChef {
        fn callbacks(chain: &mut Chain<Self>) {
            chain
                .before_validation(|_| {
                    bump(0);
                    Ok(())
                })
                .before_create(|_| {
                    bump(1);
                    Ok(())
                })
                .before_save(|_| {
                    bump(2);
                    Ok(())
                })
                .after_validation(|_| {
                    bump(3);
                    Ok(())
                })
                .after_create(|_| {
                    bump(4);
                    Ok(())
                })
                .after_save(|_| {
                    bump(5);
                    Ok(())
                });
        }
    }
}

/// `Person` with `validate :should_be_cool, on: :create`, and `Reference` with
/// `belongs_to :person, autosave: true` (`autosave_does_not_pass_through_non_custom_validation_contexts`).
pub mod cool {
    use loco_orm::prelude::*;

    fn be_cool(first_name: &String) -> std::result::Result<(), String> {
        if first_name == "cool" {
            Ok(())
        } else {
            Err("not cool".to_owned())
        }
    }

    /// `Person`: only a new person must be cool.
    #[model(table_name = "people")]
    pub struct CoolPerson {
        pub id: Id<CoolPerson>,
        #[validate(custom = be_cool, on = create)]
        pub first_name: String,
        #[timestamp(created)]
        pub created_at: NaiveDateTime,
        #[timestamp(updated)]
        pub updated_at: NaiveDateTime,
    }
    crate::ser_model!(CoolPerson);

    /// `Reference`: `belongs_to :person, autosave: true`.
    #[model(table_name = "references")]
    #[belongs_to(person: CoolPerson, foreign_key = person_id, autosave)]
    pub struct CoolReference {
        pub id: Id<CoolReference>,
        pub person_id: Option<Id<CoolPerson>>,
    }
    crate::ser_model!(CoolReference);
}
