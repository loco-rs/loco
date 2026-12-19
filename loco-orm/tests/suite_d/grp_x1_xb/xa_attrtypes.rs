//! Unit XA (D1909): an attribute type decides what a change is (`changed?`), and an expression is read
//! through an attribute type (`typed_as` / `as_db`). SQLite always, PostgreSQL when `ORM_PG_URL` is set.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::common;

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::sql::{as_db, typed_as};
use loco_orm::types::{Attr, AttributeInput, AttributeType};
use loco_orm::Dialect;

pub struct Caseless;
impl AttributeType for Caseless {
    type Value = String;
    type Db = String;
    fn cast(input: AttributeInput) -> Result<Option<String>> {
        Ok(match input {
            AttributeInput::Text(s) => Some(s),
            _ => None,
        })
    }
    fn deserialize(db: String) -> String {
        db
    }
    fn serialize(value: &String) -> String {
        value.clone()
    }
    fn changed(old: &String, new: &String) -> bool {
        old.to_lowercase() != new.to_lowercase()
    }
}

pub struct Cents;
impl AttributeType for Cents {
    type Value = i64;
    type Db = i64;
    fn cast(input: AttributeInput) -> Result<Option<i64>> {
        Ok(match input {
            AttributeInput::Int(n) => Some(n),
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

#[model(table_name = "xa_attr_items")]
pub struct Item {
    pub id: Id<Item>,
    pub code: Attr<Caseless>,
    pub other: Option<Attr<Caseless>>,
    pub price: Attr<Cents>,
}

#[tokio::test]
async fn a_type_decides_what_a_change_is() {
    for db in common::dbs("xa_attrtypes").await {
        raw::execute("DROP TABLE IF EXISTS xa_attr_items")
            .run()
            .on(&db)
            .await
            .unwrap();
        let id = if db.dialect() == Dialect::Postgres {
            "id bigserial PRIMARY KEY"
        } else {
            "id INTEGER PRIMARY KEY AUTOINCREMENT"
        };
        raw::execute(&format!("CREATE TABLE xa_attr_items ({id}, code varchar(20) NOT NULL, other varchar(20), price bigint NOT NULL)"))
            .run().on(&db)
            .await
            .unwrap();
        let item = Item::new()
            .set(Item::code, Attr("abc".to_owned()))
            .set(Item::price, Attr(100))
            .create()
            .on(&db)
            .await
            .unwrap();
        // Same value in another case: no change (Rails `changed?` of the type).
        assert!(!item
            .change()
            .set(Item::code, Attr("ABC".to_owned()))
            .will_save_change_to(Item::code));
        assert!(!item
            .change()
            .set(Item::code, Attr("ABC".to_owned()))
            .has_changes_to_save());
        // A different value is.
        assert!(item
            .change()
            .set(Item::code, Attr("xyz".to_owned()))
            .will_save_change_to(Item::code));
        // NULL to a value, and the default comparison of another type.
        assert!(item
            .change()
            .set(Item::other, Some(Attr("a".to_owned())))
            .will_save_change_to(Item::other));
        assert!(!item
            .change()
            .set(Item::price, Attr(100))
            .has_changes_to_save());
        assert!(item
            .change()
            .set(Item::price, Attr(101))
            .has_changes_to_save());
        // The record is written with what was assigned when it does change.
        let saved = item
            .change()
            .set(Item::code, Attr("XYZ".to_owned()))
            .update()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(saved.code.0, "XYZ");

        // An expression read through the attribute type: `price * 2` is a `Cents`.
        let doubled: Vec<Attr<Cents>> = Item::query()
            .select(typed_as::<Cents, _>(as_db::<Cents, _>(Item::price) * 2))
            .all()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(doubled.into_iter().map(|c| c.0).collect::<Vec<_>>(), [200]);
    }
}
