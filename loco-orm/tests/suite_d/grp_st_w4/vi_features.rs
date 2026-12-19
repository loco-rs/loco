//! Unit VI (D249): decimal transients, `find` lookups, an empty `any_of`, context-aware
//! associated validation, a duck-typed `Valid`, and the `Messages` locale chain. SQLite always,
//! Postgres when `ORM_PG_URL` is set. `docs/guide/querying.md` §137 is `guide_decimal_transient`,
//! `guide_key_not_found` and `guide_associated_contexts`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use loco_orm::error::{ErrorKind, ValidationErrors};
use loco_orm::messages::Messages;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::validate::{Context, DecimalCast, DecimalInput, Valid, ValidationContext};
use loco_orm::Dialect;

fn d(unscaled: i64, scale: u32) -> Decimal {
    Decimal::new(unscaled, scale)
}

fn near_99_99() -> Decimal {
    d(9999, 2)
}

/// `attribute :price, :decimal, precision: 4, scale: 2` with `less_than_or_equal_to: 99.99`.
#[model(table_name = "vi_prices")]
pub struct Price {
    pub id: Id<Price>,
    #[transient(decimal(precision = 4, scale = 2))]
    #[validate(range(max = near_99_99(), digits = 4))]
    pub amount: Decimal,
}

/// A table keyed on a string, whose `find` message names the column.
#[model(table_name = "vi_cars")]
pub struct Car {
    #[primary_key]
    pub name: String,
    pub wheels: i32,
}

/// A composite key.
#[model(table_name = "vi_pairs", primary_key = (a, b))]
pub struct Pair {
    pub a: i32,
    pub b: i32,
}

#[model(table_name = "vi_notes")]
pub struct Note {
    pub id: Id<Note>,
    pub body: Option<String>,
}

/// `validates_presence_of :title, on: :audit`.
#[model(table_name = "vi_posts")]
#[has_many(notes: Reviewed, foreign_key = post_id)]
pub struct Post {
    pub id: Id<Post>,
    #[validate(presence, on = audit)]
    pub title: Option<String>,
}

/// `validates_presence_of :body, on: :audit`.
#[model(table_name = "vi_reviews")]
pub struct Reviewed {
    pub id: Id<Reviewed>,
    pub post_id: Option<i64>,
    #[validate(presence, on = audit)]
    pub body: Option<String>,
}

const SQLITE_DDL: [&str; 5] = [
    "CREATE TABLE vi_pairs (a INTEGER NOT NULL, b INTEGER NOT NULL, PRIMARY KEY (a, b))",
    "CREATE TABLE vi_cars (name TEXT PRIMARY KEY, wheels INTEGER NOT NULL)",
    "CREATE TABLE vi_notes (id INTEGER PRIMARY KEY AUTOINCREMENT, body TEXT)",
    "CREATE TABLE vi_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT)",
    "CREATE TABLE vi_reviews (id INTEGER PRIMARY KEY AUTOINCREMENT, post_id INTEGER, body TEXT)",
];

const POSTGRES_DDL: [&str; 10] = [
    "DROP TABLE IF EXISTS vi_pairs",
    "CREATE TABLE vi_pairs (a integer NOT NULL, b integer NOT NULL, PRIMARY KEY (a, b))",
    "DROP TABLE IF EXISTS vi_cars",
    "CREATE TABLE vi_cars (name text PRIMARY KEY, wheels integer NOT NULL)",
    "DROP TABLE IF EXISTS vi_notes",
    "CREATE TABLE vi_notes (id bigserial PRIMARY KEY, body text)",
    "DROP TABLE IF EXISTS vi_posts",
    "CREATE TABLE vi_posts (id bigserial PRIMARY KEY, title text)",
    "DROP TABLE IF EXISTS vi_reviews",
    "CREATE TABLE vi_reviews (id bigserial PRIMARY KEY, post_id bigint, body text)",
];

/// `attribute :n, :decimal, precision:, scale:`: floats round through their shortest text.
fn guide_decimal_transient() {
    // 99.994 and 99.999 as text, a float and a decimal
    for raw in [
        DecimalInput::from("99.994"),
        DecimalInput::from(99.994_f64),
        DecimalInput::from(d(99_994, 3)),
    ] {
        let price = Price::new().set(Price::amount, raw);
        assert_eq!(price.attribute(Price::amount), Some(d(9999, 2)));
        assert!(price.validate().is_ok());
    }
    for raw in [
        DecimalInput::from("99.999"),
        DecimalInput::from(99.999_f64),
        DecimalInput::from(d(99_999, 3)),
    ] {
        let price = Price::new().set(Price::amount, raw);
        assert_eq!(price.attribute(Price::amount), Some(d(10_000, 2)));
        assert_eq!(
            price
                .validate()
                .unwrap_err()
                .kinds_on(Price::amount)
                .collect::<Vec<_>>(),
            [&ErrorKind::LessThanOrEqualTo {
                count: "99.99".into()
            }]
        );
    }
    // The cast alone: scale rounds half away from zero, precision applies to floats.
    let cast = DecimalCast::new(Some(5), None);
    assert_eq!(cast.cast(123.455_f64), Some(d(12_346, 2)));
    assert_eq!(cast.cast(123.454_f64), Some(d(12_345, 2)));
    assert_eq!(
        DecimalCast::new(None, Some(2)).cast(1.001_f64),
        Some(d(100, 2))
    );
    assert_eq!(
        DecimalCast::new(None, None).cast("not a number"),
        Some(Decimal::ZERO)
    );
    assert_eq!(DecimalCast::new(None, None).cast(65.6_f64), Some(d(656, 1)));
    // `ActiveModel::Type::Decimal` on these inputs (values from the same casts run in Ruby)
    let cases: [(Option<u32>, Option<u32>, DecimalInput, Option<Decimal>); 23] = [
        (Some(5), None, 123.455.into(), Some(d(12_346, 2))),
        (Some(5), None, 123.456.into(), Some(d(12_346, 2))),
        (Some(5), None, 123.454.into(), Some(d(12_345, 2))),
        (Some(4), Some(2), 99.999.into(), Some(d(100, 0))),
        (Some(4), Some(2), "99.994".into(), Some(d(9999, 2))),
        (None, Some(2), 1.005.into(), Some(d(101, 2))),
        (None, Some(2), "1.005".into(), Some(d(101, 2))),
        (None, Some(2), 1.001.into(), Some(d(100, 2))),
        (None, Some(2), (-1.005).into(), Some(d(-101, 2))),
        (None, Some(2), 2.675.into(), Some(d(268, 2))),
        (None, None, "12abc".into(), Some(d(12, 0))),
        (None, None, "  ".into(), None),
        (None, None, "".into(), None),
        (None, None, "1_000".into(), Some(d(1000, 0))),
        (None, None, "1__0".into(), Some(d(1, 0))),
        (None, None, "0x1A".into(), Some(d(0, 0))),
        (None, None, "1e3".into(), Some(d(1000, 0))),
        (None, None, DecimalInput::Nil, None),
        (Some(3), None, 1234.5.into(), Some(d(1230, 0))),
        (Some(20), Some(2), (0.1_f64 + 0.2).into(), Some(d(3, 1))),
        (None, Some(0), 2.5.into(), Some(d(3, 0))),
        (Some(2), None, 0.155.into(), Some(d(16, 2))),
        (None, Some(1), 0.25.into(), Some(d(3, 1))),
    ];
    for (precision, scale, input, expected) in cases {
        assert_eq!(
            DecimalCast::new(precision, scale).cast(input.clone()),
            expected,
            "{input:?} at {precision:?}/{scale:?}"
        );
    }
}

/// `find` names the key column and the ids as Rails does.
async fn guide_key_not_found(db: &Db) -> Result<()> {
    let one = Car::find("Hello World!".to_owned())
        .on(db)
        .await
        .unwrap_err();
    assert!(one.is_not_found());
    assert_eq!(one.label(), "not_found");
    assert_eq!(
        one.to_string(),
        "Couldn't find Car with 'name'=\"Hello World!\""
    );
    let many = Car::find_many(["Hello".to_owned(), "World!".to_owned()])
        .on(db)
        .await
        .unwrap_err();
    assert_eq!(
        many.to_string(),
        "Couldn't find all Cars with 'name': (\"Hello\", \"World!\") (found 0 results, but was looking for 2)."
    );
    Car::new()
        .set(Car::name, "Beetle")
        .set(Car::wheels, 4)
        .create()
        .on(db)
        .await?;
    let partial = Car::find_many(["Beetle".to_owned(), "Ghost".to_owned()])
        .on(db)
        .await
        .unwrap_err();
    assert_eq!(
        partial.to_string(),
        "Couldn't find all Cars with 'name': (\"Beetle\", \"Ghost\") (found 1 results, but was looking for 2)."
    );
    assert_eq!(Car::find("Beetle".to_owned()).on(db).await?.wheels, 4);
    // Rails' `ids.uniq`: a repeated id is named and counted once
    let repeated = Car::find_many(["Ghost".to_owned(), "Ghost".to_owned(), "Wraith".to_owned()])
        .on(db)
        .await
        .unwrap_err();
    assert_eq!(
        repeated.to_string(),
        "Couldn't find all Cars with 'name': (\"Ghost\", \"Wraith\") (found 0 results, but was looking for 2)."
    );
    // a composite key is an array in the message
    let pair = Pair::find((1, 2)).on(db).await.unwrap_err();
    assert_eq!(
        pair.to_string(),
        "Couldn't find Pair with '[\"a\", \"b\"]'=[1, 2]"
    );
    Ok(())
}

/// `where(author: [])` is `1 = 0`; `Cond::never()` stays `FALSE`.
fn empty_any_of_is_one_equals_zero() {
    for dialect in [Dialect::Sqlite, Dialect::Postgres] {
        let empty = Note::query()
            .filter(Cond::any_of(Vec::<Cond<Note>>::new()))
            .select(Note::id)
            .to_sql(dialect)
            .unwrap();
        assert_eq!(empty, r#"SELECT "vi_notes"."id" FROM "vi_notes" WHERE 1=0"#);
        let never = Note::query()
            .filter(Cond::<Note>::never())
            .select(Note::id)
            .to_sql(dialect)
            .unwrap();
        assert_eq!(
            never,
            r#"SELECT "vi_notes"."id" FROM "vi_notes" WHERE FALSE"#
        );
    }
}

/// `validates_associated :notes, on: :audit, message: ".."`, validated in the owner's context.
async fn guide_associated_contexts(db: &Db) -> Result<()> {
    let post = Post::new()
        .set(Post::title, "Hello")
        .create()
        .on(db)
        .await?;
    let blank = Reviewed::new()
        .set(Reviewed::post_id, *post.id.get())
        .create()
        .on(db)
        .await?;
    let held = [blank];
    let notes = || Post::notes.holding(&held).on(PostContext::Audit);
    // the default context skips the rule; `:audit` runs it and passes the context along
    assert!(post.valid_with(notes()).is_ok());
    let errors = post.valid_in_with(PostContext::Audit, notes()).unwrap_err();
    assert_eq!(
        errors.on_relation(Post::notes).collect::<Vec<_>>(),
        ["is invalid"]
    );
    let worded = || notes().message("has blank reviews");
    let errors = post
        .valid_in_with(PostContext::Audit, worded())
        .unwrap_err();
    assert_eq!(
        errors.on_relation(Post::notes).collect::<Vec<_>>(),
        ["has blank reviews"]
    );
    // a rule on `create` runs only when the owner is validated in the create context
    let created = || Post::notes.holding(&held).on(Context::Create);
    assert!(post.valid_with(created()).is_ok());
    assert!(post.valid_in_with(Context::Create, created()).is_ok());
    // the child answers for the context by name
    assert!(Valid::check_in(&held[0], Some(ReviewedContext::Audit.context_name())).is_err());
    assert!(Valid::check_in(&held[0], None).is_ok());
    Ok(())
}

/// A caller's own type that answers `valid` (Rails' duck-typed associated object).
struct Stub(bool);

impl Valid for Stub {
    type Model = Reviewed;
    fn check(&self) -> std::result::Result<(), ValidationErrors> {
        if self.0 {
            Ok(())
        } else {
            let mut errors = ValidationErrors::new();
            errors.add(Reviewed::body, "stubbed failure");
            Err(errors)
        }
    }
}

fn duck_typed_children() {
    let ok = [Stub(true), Stub(true)];
    assert!(Post::new()
        .validate_children(Post::notes.holding(&ok))
        .is_ok());
    let mixed = [Stub(true), Stub(false)];
    let errors = Post::new()
        .validate_children(Post::notes.holding(&mixed))
        .unwrap_err();
    assert_eq!(
        errors.on_relation(Post::notes).collect::<Vec<_>>(),
        ["is invalid"]
    );
}

/// A catalogue names its parent locale; each scope asks the chain before the next scope.
fn message_locale_chain() {
    let en = Messages::new().attribute_message(Note::body, &ErrorKind::Taken, "custom en message");
    let en_us = Messages::new()
        .default_message(&ErrorKind::Taken, "generic en-US fallback")
        .fallback(en);
    assert_eq!(
        en_us.generate_message(Note::body, &ErrorKind::Taken, None, Some("x")),
        "custom en message"
    );
    assert_eq!(
        en_us.generate_message(Note::id, &ErrorKind::Taken, None, Some("x")),
        "generic en-US fallback"
    );
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    guide_decimal_transient();
    guide_key_not_found(db).await?;
    empty_any_of_is_one_equals_zero();
    guide_associated_contexts(db).await?;
    duck_typed_children();
    message_locale_chain();
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("vi_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for statement in [
        "DROP TABLE vi_pairs",
        "DROP TABLE vi_reviews",
        "DROP TABLE vi_posts",
        "DROP TABLE vi_notes",
        "DROP TABLE vi_cars",
    ] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
