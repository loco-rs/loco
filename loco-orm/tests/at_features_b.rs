//! Unit AT (D254-F2): per-key dirty tracking of a `Json<T>` document (`Key`). Behaviour runs on SQLite
//! always and on PostgreSQL when `ORM_PG_URL` is set. `docs/guide/querying.md` §141.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

#[path = "w4_support/common.rs"]
mod common;

use loco_orm::prelude::*;
use loco_orm::{raw, Dialect, Key};
use serde::{Deserialize, Serialize};

/// `store :settings, accessors: [:color, :homepage]`: the typed document.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub homepage: Option<String>,
}

/// `store :spouse, accessors: [:name], prefix: :partner`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Spouse {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// A user with two stores.
#[model(table = "at_users")]
pub struct Member {
    pub id: Id<Member>,
    pub name: Option<String>,
    pub settings: Option<Json<Settings>>,
    pub spouse: Option<Json<Spouse>>,
}

impl Member {
    pub const COLOR: Key<Self, Settings, Option<String>> =
        Key::new(Self::settings, |s| s.color.clone());
    pub const HOMEPAGE: Key<Self, Settings, Option<String>> =
        Key::new(Self::settings, |s| s.homepage.clone());
    pub const PARTNER_NAME: Key<Self, Spouse, Option<String>> =
        Key::new(Self::spouse, |s| s.name.clone());
}

fn ddl(dialect: Dialect) -> Vec<&'static str> {
    match dialect {
        Dialect::Sqlite => vec![
            "CREATE TABLE at_users (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT, settings TEXT, spouse TEXT)",
        ],
        Dialect::Postgres => vec![
            "CREATE TABLE at_users (id bigserial PRIMARY KEY, name text, settings json, spouse json)",
        ],
        _ => vec![],
    }
}

async fn databases(name: &str) -> Vec<Db> {
    let mut out = Vec::new();
    for db in common::dbs(name).await {
        for statement in ddl(db.dialect()) {
            raw::execute(statement).run(&db).await.unwrap();
        }
        out.push(db);
    }
    out
}

fn doc(color: Option<&str>) -> Json<Settings> {
    Json(Settings {
        color: color.map(str::to_owned),
        homepage: None,
    })
}

async fn john(db: &Db) -> Member {
    Member::new()
        .name("John")
        .settings(doc(Some("black")))
        .spouse(Json(Spouse {
            name: Some("Dallas".into()),
        }))
        .create(db)
        .await
        .unwrap()
}

// ---- per-key dirty tracking ----------------------------------------------------------

#[tokio::test]
async fn guide_store_key_changes() {
    for db in databases("at_key_changes").await {
        let john = john(&db).await;
        // `@john.color = "red"`: the column and the key change; the sibling key does not.
        let change = john.clone().change().settings(doc(Some("red")));
        assert!(change.will_save_change_to(Member::settings));
        assert!(change.will_save_change_to_key(Member::COLOR));
        assert!(!change.will_save_change_to_key(Member::HOMEPAGE));
        assert_eq!(
            change.attribute_change_key(Member::COLOR),
            Some((Some("black".to_owned()), Some("red".to_owned())))
        );
        assert_eq!(change.attribute_change_key(Member::HOMEPAGE), None);
        assert_eq!(
            change.attribute_was_key(Member::COLOR),
            Some("black".to_owned())
        );

        // Changing it back: neither the column nor the key is changed.
        let back = change.settings(doc(Some("black")));
        assert!(!back.will_save_change_to(Member::settings));
        assert!(!back.will_save_change_to_key(Member::COLOR));

        // A whole new document that reads the same color: the column changes, the key does not.
        let whole = john.clone().change().settings(Json(Settings {
            color: Some("black".into()),
            homepage: Some("37signals.com".into()),
        }));
        assert!(whole.will_save_change_to(Member::settings));
        assert!(!whole.will_save_change_to_key(Member::COLOR));
        assert!(whole.will_save_change_to_key(Member::HOMEPAGE));

        // Nullifying the store.
        let none = john.change().settings(None::<Json<Settings>>);
        assert_eq!(
            none.attribute_change_key(Member::COLOR),
            Some((Some("black".to_owned()), None))
        );
    }
}

#[tokio::test]
async fn a_new_record_has_no_key_changes_until_the_document_is_set() {
    let new = Member::new();
    assert!(!new.will_save_change_to_key(Member::COLOR));
    assert_eq!(new.attribute_was_key(Member::COLOR), None);
    assert_eq!(new.attribute_change_key(Member::COLOR), None);
    let new = new.settings(doc(Some("red")));
    assert!(new.will_save_change_to_key(Member::COLOR));
    assert_eq!(
        new.attribute_change_key(Member::COLOR),
        Some((None, Some("red".to_owned())))
    );
    // A store that is NULL reads as the empty document: the prefixed key of the spouse too.
    let unset = Member::new();
    assert_eq!(unset.attribute_was_key(Member::PARTNER_NAME), None);
}

#[tokio::test]
async fn guide_store_saved_key_changes() {
    for db in databases("at_key_saved").await {
        let john = john(&db).await;
        // Write the sibling first, then the key under test.
        let john = john
            .change()
            .settings(Json(Settings {
                color: Some("black".into()),
                homepage: Some("http://www.example.com".into()),
            }))
            .update(&db)
            .await
            .unwrap();
        let saved = john
            .change()
            .settings(Json(Settings {
                color: Some("red".into()),
                homepage: Some("http://www.example.com".into()),
            }))
            .update_saved(&db)
            .await
            .unwrap();
        assert!(saved.saved_change_to_key(Member::COLOR));
        assert_eq!(
            saved.saved_key_change(Member::COLOR),
            Some((Some("black".to_owned()), Some("red".to_owned())))
        );
        assert!(!saved.saved_change_to_key(Member::HOMEPAGE));
        assert_eq!(saved.saved_key_change(Member::HOMEPAGE), None);
        assert_eq!(
            saved.key_before_last_save(Member::COLOR),
            Some("black".to_owned())
        );
        // A key the write left alone still holds its value.
        assert_eq!(
            saved.key_before_last_save(Member::HOMEPAGE),
            Some("http://www.example.com".to_owned())
        );
        // After the write the record is clean.
        let john = saved.into_record();
        assert_eq!(
            john.clone().change().attribute_change_key(Member::COLOR),
            None
        );

        // A prefixed key (`partner_name`) through the same API.
        let saved = john
            .change()
            .spouse(Json(Spouse {
                name: Some("Lena".into()),
            }))
            .update_saved(&db)
            .await
            .unwrap();
        assert_eq!(
            saved.saved_key_change(Member::PARTNER_NAME),
            Some((Some("Dallas".to_owned()), Some("Lena".to_owned())))
        );
        let reloaded = Member::find(saved.id, &db).await.unwrap();
        assert_eq!(
            reloaded.spouse.map(|s| s.0.name),
            Some(Some("Lena".to_owned()))
        );
    }
}

// ---- filter_attributes ---------------------------------------------------------------
