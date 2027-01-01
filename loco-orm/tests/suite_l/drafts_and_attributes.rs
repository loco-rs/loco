//! What a record keeps besides its columns: `#[transient]` values after a write, the draft of a refused create,
//! the float a decimal was given as. Each expectation is what `ActiveRecord` 8.1 does.
//!
//! `SQLite` always, PostgreSQL when `ORM_PG_URL` is set.

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::validate::{Context, DecimalInput};
use loco_orm::types::AttributeInput;
use loco_orm::Dialect;

use crate::common;

#[model(table_name = "da_pets")]
pub struct Pet {
    pub id: Id<Pet>,
    pub name: Option<String>,
    #[transient]
    #[validate(presence)]
    pub nickname: Option<String>,
    #[transient]
    #[validate(acceptance)]
    pub terms: bool,
}

/// Refused without a title; its `before_save` counts nothing, it makes the model a hooked one.
#[model(table_name = "da_posts", callbacks)]
pub struct Post {
    pub id: Id<Post>,
    #[validate(presence)]
    pub title: Option<String>,
    pub body: Option<String>,
    pub created_at: Option<Timestamp>,
}

impl Callbacks for Post {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.after_create(|_| Ok(()));
    }
}

#[model(table_name = "da_prices")]
pub struct Price {
    pub id: Id<Price>,
    #[validate(numericality(equal_to = 1_000_000_000.123_454))]
    pub amount: Decimal,
}

#[model(table_name = "da_orders")]
pub struct Order {
    pub id: Id<Order>,
    #[validate(numericality)]
    pub price: Option<Decimal>,
    #[validate(numericality(only_integer, less_than = 100))]
    pub seats: i64,
    #[validate(numericality(greater_than = 1))]
    pub weight: Option<i32>,
}

#[model(table_name = "da_pets")]
pub struct Form {
    pub id: Id<Form>,
    #[validate(presence(on = create))]
    pub name: Option<String>,
}

async fn dbs(name: &str) -> Vec<Db> {
    let mut out = vec![Db::connect("sqlite::memory:").await.unwrap()];
    out.extend(common::pg(name).await);
    for db in &out {
        let id = match db.dialect() {
            Dialect::Postgres => "BIGSERIAL PRIMARY KEY",
            _ => "INTEGER PRIMARY KEY AUTOINCREMENT",
        };
        for (table, columns) in [
            ("da_pets", "name TEXT"),
            ("da_posts", "title TEXT, body TEXT, created_at TIMESTAMP"),
            ("da_prices", "amount NUMERIC NOT NULL"),
            (
                "da_orders",
                "price NUMERIC, seats BIGINT NOT NULL, weight INTEGER",
            ),
        ] {
            raw::execute(&format!("CREATE TABLE {table} (id {id}, {columns})"))
                .run()
                .on(db)
                .await
                .unwrap();
        }
    }
    out
}

fn pet() -> loco_orm::Build<Pet> {
    Pet::new()
        .set(Pet::name, "Fancy Pants")
        .set(Pet::nickname, "Fancy")
        .set(Pet::terms, true)
}

#[tokio::test]
async fn a_written_record_keeps_its_transient_values() {
    for db in dbs("da_transient").await {
        let made = pet().create().on(&db).await.unwrap();
        assert_eq!(made.nickname.as_deref(), Some("Fancy"));
        assert!(made.terms);
        made.valid().on(&db).await.unwrap();

        // The record is validated whole, so what it holds counts for an update of another column.
        let renamed = made.change().set(Pet::name, "Plain").update();
        let renamed = renamed.on(&db).await.unwrap();
        assert_eq!(renamed.name.as_deref(), Some("Plain"));
        assert_eq!(renamed.nickname.as_deref(), Some("Fancy"));

        let change = renamed.change().set(Pet::nickname, "Plainer");
        assert_eq!(
            change.attribute_was(Pet::nickname).as_deref(),
            Some("Fancy")
        );
        let changed = change.update().on(&db).await.unwrap();
        assert_eq!(changed.nickname.as_deref(), Some("Plainer"));

        let cleared = changed.change().set(Pet::nickname, "");
        assert!(cleared.validate().is_err());

        // A loaded one holds none, and a `bool` nobody assigned is Rails' nil: it is not a refused box.
        let loaded = Pet::find(changed.id).on(&db).await.unwrap();
        assert_eq!(loaded.nickname, None);
        let errors = match loaded.valid().on(&db).await {
            Err(Error::Validation(errors)) => errors,
            other => panic!("{other:?}"),
        };
        assert_eq!(errors.attribute_names(), ["nickname"]);
    }
}

#[tokio::test]
async fn a_refused_create_gives_its_record_back() {
    for db in dbs("da_refused").await {
        let refused = Post::new().set(Post::body, "text").create().on(&db).await;
        let Err(Error::Validation(invalid)) = refused else {
            panic!("a post without a title was stored");
        };
        assert!(invalid.record::<Pet>().is_none());
        let draft = invalid.record::<Post>().unwrap();
        assert_eq!(draft.attribute(Post::body).as_deref(), Some("text"));
        // The timestamp of the refused create is not the record's.
        assert_eq!(draft.attribute(Post::created_at), None);
        let stored = draft.set(Post::title, "Title").create().on(&db).await;
        assert_eq!(stored.unwrap().body.as_deref(), Some("text"));

        // The record is no part of what the errors are, and not shown with them.
        let checked = Post::new().set(Post::body, "text").validate();
        assert_eq!(checked.unwrap_err(), invalid);
        assert!(!format!("{invalid:?}").contains("text"));
    }
}

#[tokio::test]
async fn numericality_reads_a_float_at_fifteen_digits() {
    let given = |value: DecimalInput| Price::new().set(Price::amount, value).validate();
    // Rails: a float and a text are read with `to_d(15)`, a `BigDecimal` is compared as it is.
    assert!(given(1_000_000_000.123_454_5.into()).is_ok());
    assert!(given("1000000000.1234545".into()).is_ok());
    assert!(given(Decimal::new(10_000_000_001_234_545, 7).into()).is_err());
    assert!(given(1_000_000_000.123_46.into()).is_err());
    for db in dbs("da_float").await {
        if db.dialect() == Dialect::Sqlite {
            // It refuses to store the 17 digits; the rule is the same.
            continue;
        }
        let price = |value: f64| Price::new().set(Price::amount, DecimalInput::from(value));
        let made = price(1_000_000_000.123_454_5).create().on(&db).await;
        let made = made.unwrap();
        // The write is of the value given.
        assert_eq!(made.amount, Decimal::new(10_000_000_001_234_545, 7));
        let rows = vec![
            price(1_000_000_000.123_454_5),
            price(1_000_000_000.123_454_5),
        ];
        let rows = Price::query().create_all(rows).on(&db).await.unwrap();
        assert_eq!(rows.len(), 2);

        let change = |value: DecimalInput| rows[0].change().set(Price::amount, value);
        assert!(change("1000000000.1234539".into()).validate().is_ok());
        let updated = change(1_000_000_000.123_453_9.into()).update().on(&db);
        assert_eq!(
            updated.await.unwrap().amount,
            Decimal::new(10_000_000_001_234_539, 7)
        );
        assert!(change(Decimal::new(10_000_000_001_234_539, 7).into())
            .validate()
            .is_err());
    }
}

#[tokio::test]
async fn timestamps_of_an_existing_table_take_a_default() {
    use loco_orm::migrate::{Migrations, Migrator};
    let now = Timestamp::from_timestamp(1_700_000_000, 0).unwrap();
    for db in dbs("da_stamps").await {
        let pet = pet().create().on(&db).await.unwrap();
        let stamps = common::F(|s| {
            s.change_table("da_pets", |t| {
                let now = Timestamp::from_timestamp(1_700_000_000, 0).unwrap();
                t.timestamps().default(now);
            });
        });
        let migrator = Migrator::new(&db, Migrations::new().add(1, "stamps", stamps));
        migrator.up().await.unwrap();
        let sql = format!(
            "SELECT created_at, updated_at FROM da_pets WHERE id = {}",
            pet.id
        );
        let row = raw::query::<(Timestamp, Timestamp)>(&sql)
            .one()
            .on(&db)
            .await;
        assert_eq!(row.unwrap(), (now, now));
    }
}

#[tokio::test]
async fn no_context_runs_no_rule_with_on() {
    assert!(Form::new().validate().is_err());
    assert!(Form::new().context(Context::None).validate().is_ok());
    assert!(Form::new().context(Context::Create).validate().is_err());
}

#[tokio::test]
async fn an_unlocked_query_sends_no_lock() {
    let locked = Pet::query().lock().skip_locked();
    assert!(locked.locked());
    let sql = locked.unlocked().to_sql(Dialect::Postgres).unwrap();
    assert_eq!(sql, Pet::query().to_sql(Dialect::Postgres).unwrap());
}

#[test]
fn numericality_checks_a_text_before_its_cast() {
    // Rails: the rule reads `price_before_type_cast`; the cast of "abcd" is 0.
    let order = || Order::new().set(Order::seats, 4).set(Order::weight, 2);
    let valid = |order: loco_orm::Build<Order>| {
        let errors = order.validate().err();
        errors.map_or_else(Vec::new, |errors| errors.full_messages())
    };
    let priced = |text: &str| valid(order().set(Order::price, DecimalInput::from(text)));
    for number in ["12", " 12.50 ", "1e3", "1_000"] {
        assert!(priced(number).is_empty(), "{number}");
    }
    for text in ["abcd", "12abc", "0x1f", "", "  "] {
        assert_eq!(priced(text), ["Price is not a number"], "{text:?}");
    }

    let order = || order().set(Order::price, Decimal::ONE);
    let seated = |text: &str| valid(order().assign(Order::seats, text).unwrap());
    assert!(seated("5").is_empty());
    assert_eq!(seated("5 seats"), ["Seats is not a number"]);
    assert_eq!(seated("5.0"), ["Seats must be an integer"]);
    assert_eq!(seated("500"), ["Seats must be less than 100"]);
    // The fraction the column cuts off still counts.
    let weighed = |text: &str| valid(order().assign(Order::weight, text).unwrap());
    assert!(weighed("1.5").is_empty());
    assert_eq!(weighed("0.5"), ["Weight must be greater than 1"]);

    // A later value takes the place of the text, and a text that of a value.
    let refused = order().set(Order::price, DecimalInput::from("abcd"));
    assert_eq!(valid(refused.clone()), ["Price is not a number"]);
    assert!(valid(refused.clone().set(Order::price, Decimal::TWO)).is_empty());
    assert!(valid(refused.set(Order::price, DecimalInput::from("3"))).is_empty());
}

#[test]
fn numericality_checks_a_number_before_its_cast() {
    // Rails: an integer attribute given 7.5 holds 7, and the rule reads the 7.5.
    let order = || {
        let order = Order::new().set(Order::price, Decimal::ONE);
        order.set(Order::seats, 4).set(Order::weight, 2)
    };
    let valid = |order: loco_orm::Build<Order>| {
        let errors = order.validate().err();
        errors.map_or_else(Vec::new, |errors| errors.full_messages())
    };
    let seated = |value: AttributeInput| valid(order().assign(Order::seats, value).unwrap());
    let integer = ["Seats must be an integer"];
    assert!(seated(7.into()).is_empty());
    assert_eq!(seated(7.5.into()), integer);
    assert_eq!(seated(7.0.into()), integer);
    assert_eq!(seated(Decimal::new(75, 1).into()), integer);
    assert_eq!(seated(serde_json::json!(7.5).into()), integer);
    assert!(seated(serde_json::json!(7).into()).is_empty());
    assert_eq!(seated(serde_json::json!("7.5").into()), integer);
    assert_eq!(seated(true.into()), ["Seats is not a number"]);

    // A bound is held against the number given.
    let weighed = |value: f64| valid(order().assign(Order::weight, value).unwrap());
    assert!(weighed(1.5).is_empty());
    assert_eq!(weighed(0.5), ["Weight must be greater than 1"]);

    let refused = order().assign(Order::seats, 7.5).unwrap();
    assert!(valid(refused.clone().set(Order::seats, 7)).is_empty());
    assert!(valid(refused.assign(Order::seats, 8).unwrap()).is_empty());
}

#[tokio::test]
async fn an_update_checks_a_text_before_its_cast() {
    for db in dbs("da_text").await {
        let made = Order::new()
            .assign(Order::price, "12.50")
            .and_then(|order| order.assign(Order::seats, "4"))
            .and_then(|order| order.assign(Order::weight, "2"))
            .unwrap();
        let made = made.create().on(&db).await.unwrap();
        assert_eq!(made.price, Some(Decimal::new(1250, 2)));

        let changed = made.change().set(Order::price, DecimalInput::from("abcd"));
        assert!(changed.validate().is_err());
        assert!(changed.clone().update().on(&db).await.is_err());
        let changed = changed.set(Order::price, DecimalInput::from("7"));
        let saved = changed.update().on(&db).await.unwrap();
        assert_eq!(saved.price, Some(Decimal::from(7)));

        let changed = saved.change().assign(Order::seats, "many").unwrap();
        assert!(changed.update().on(&db).await.is_err());
        let changed = saved.change().assign(Order::seats, 9.5).unwrap();
        assert!(changed.update().on(&db).await.is_err());
        let changed = saved.change().assign(Order::seats, "9").unwrap();
        assert_eq!(changed.update().on(&db).await.unwrap().seats, 9);
        assert_eq!(Order::all().on(&db).await.unwrap().len(), 1);
    }
}
