//! Unit XA (D1851): an assignment that normalizes to the stored value is not a change (Rails
//! `normalizes` runs on assignment), and a NOT NULL column of the attribute API (`Attr<T>`)
//! takes an `Attr` value in a changeset. SQLite always, PostgreSQL when `ORM_PG_URL` is set.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::common;

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::types::{Attr, AttributeInput, AttributeType};
use loco_orm::Dialect;

pub struct Cents;

impl AttributeType for Cents {
    type Value = i64;
    type Db = i64;
    #[allow(
        clippy::cast_possible_truncation,
        reason = "the test values are small and in range"
    )]
    fn cast(input: AttributeInput) -> Result<Option<i64>> {
        Ok(match input {
            AttributeInput::Int(n) => Some(n),
            AttributeInput::Text(s) => s.parse::<f64>().ok().map(|d| (d * 100.0).round() as i64),
            _ => None,
        })
    }
    fn deserialize(db: i64) -> i64 {
        db
    }
    fn serialize(value: &i64) -> i64 {
        *value
    }
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "the signature matches its callers, which pass owned values"
)]
fn squish(name: String) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[model(table_name = "xa_items")]
pub struct Item {
    pub id: Id<Item>,
    #[column(normalize = squish)]
    pub name: String,
    pub price: Attr<Cents>,
}

async fn setup(db: &Db) {
    raw::execute("DROP TABLE IF EXISTS xa_items")
        .run()
        .on(db)
        .await
        .unwrap();
    let id = if db.dialect() == Dialect::Postgres {
        "id bigserial PRIMARY KEY"
    } else {
        "id INTEGER PRIMARY KEY AUTOINCREMENT"
    };
    raw::execute(&format!(
        "CREATE TABLE xa_items ({id}, name varchar(40) NOT NULL, price bigint NOT NULL)"
    ))
    .run()
    .on(db)
    .await
    .unwrap();
}

#[tokio::test]
async fn normalized_assignment_equal_to_the_stored_value_is_not_a_change() {
    for db in common::dbs("xa_attrs_norm").await {
        setup(&db).await;
        let item = Item::new()
            .set(Item::name, "  Anvil  ")
            .set(Item::price, Attr::<Cents>::cast(100).unwrap().unwrap())
            .create()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(item.name, "Anvil");
        let same = item.change().set(Item::name, "  Anvil   ");
        assert!(!same.has_changes_to_save());
        assert!(!same.will_save_change_to(Item::name));
        let other = item.change().set(Item::name, " Anvil  Pro ");
        assert!(other.will_save_change_to(Item::name));
        let saved = other.update_saved().on(&db).await.unwrap();
        assert_eq!(
            saved.saved_change_to(Item::name),
            Some((Some("Anvil".to_owned()), Some("Anvil Pro".to_owned())))
        );
    }
}

#[tokio::test]
async fn a_not_null_attribute_column_takes_an_attr_value() {
    for db in common::dbs("xa_attrs_attr").await {
        setup(&db).await;
        let item = Item::new()
            .set(Item::name, "a")
            .set(Item::price, Attr::<Cents>::cast("1.50").unwrap().unwrap())
            .create()
            .on(&db)
            .await
            .unwrap();
        let moved = item
            .change()
            .set(Item::price, Attr::<Cents>::cast(7).unwrap().unwrap())
            .update()
            .on(&db)
            .await
            .unwrap();
        assert_eq!((item.price.0, moved.price.0), (150, 7));
    }
}
