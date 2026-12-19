//! Unit AT (D254-F2): per-key dirty tracking of a `Json<T>` document (`Key`) and `filter_attributes`
//! (`AttrFilter`, `#[model(filter_attributes = [..])]`, `filter::set_default`). Behaviour runs on SQLite
//! always and on PostgreSQL when `ORM_PG_URL` is set. `docs/guide/querying.md` §141.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use crate::common;

use std::sync::Mutex;

use loco_orm::filter;
use loco_orm::prelude::*;
use loco_orm::{raw, Dialect, Key};
use serde::{Deserialize, Serialize};

/// `store :settings, accessors: [:color, :homepage]`: the typed document.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub homepage: Option<String>,
}

/// `store :spouse, accessors: [:name], prefix: :partner`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Spouse {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// A user with two stores.
#[model(table_name = "at_users")]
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

/// Redacts one column and any column named `*token*`.
#[model(
    table_name = "at_logins",
    filter_attributes = [AttrFilter::column(Login::password), AttrFilter::name_contains("token")]
)]
pub struct Login {
    pub id: Id<Login>,
    pub name: Option<String>,
    pub password: Option<String>,
    pub auth_token: Option<String>,
}

/// The same table, filtering nothing (`filter_attributes = []`).
#[model(table_name = "at_logins", filter_attributes = [])]
pub struct OpenLogin {
    pub id: Id<OpenLogin>,
    pub name: Option<String>,
    pub password: Option<String>,
    pub auth_token: Option<String>,
}

/// A model with the bare option: the process-wide default applies.
#[model(table_name = "at_plain", filter_attributes)]
pub struct Plain {
    pub id: Id<Plain>,
    pub name: Option<String>,
}

fn ddl(dialect: Dialect) -> Vec<&'static str> {
    match dialect {
        Dialect::Sqlite => vec![
            "CREATE TABLE at_users (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT, settings TEXT, spouse TEXT)",
            "CREATE TABLE at_logins (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT, password TEXT, auth_token TEXT)",
            "CREATE TABLE at_plain (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT)",
        ],
        Dialect::Postgres => vec![
            "CREATE TABLE at_users (id bigserial PRIMARY KEY, name text, settings json, spouse json)",
            "CREATE TABLE at_logins (id bigserial PRIMARY KEY, name text, password text, auth_token text)",
            "CREATE TABLE at_plain (id bigserial PRIMARY KEY, name text)",
        ],
        _ => vec![],
    }
}

async fn databases(name: &str) -> Vec<Db> {
    let mut out = Vec::new();
    for db in common::dbs(name).await {
        for statement in ddl(db.dialect()) {
            raw::execute(statement).run().on(&db).await.unwrap();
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
        .set(Member::name, "John")
        .set(Member::settings, doc(Some("black")))
        .set(
            Member::spouse,
            Json(Spouse {
                name: Some("Dallas".into()),
            }),
        )
        .create()
        .on(db)
        .await
        .unwrap()
}

// ---- per-key dirty tracking ----------------------------------------------------------

#[tokio::test]
async fn guide_store_key_changes() {
    for db in databases("at_key_changes").await {
        let john = john(&db).await;
        // `@john.color = "red"`: the column and the key change; the sibling key does not.
        let change = john
            .clone()
            .change()
            .set(Member::settings, doc(Some("red")));
        // `into_change` takes the record by value: the same changeset, no clone.
        assert_eq!(
            john.clone()
                .into_change()
                .set(Member::settings, doc(Some("red")))
                .changed(),
            change.changed()
        );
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
            Some(Some("black".to_owned()))
        );
        // The column changed, so a key left alone reads the previous document's value; a change that
        // leaves the column alone reads `None` (Rails `nil`).
        assert_eq!(change.attribute_was_key(Member::HOMEPAGE), Some(None));

        // Changing it back: neither the column nor the key is changed.
        let back = change.set(Member::settings, doc(Some("black")));
        assert!(!back.will_save_change_to(Member::settings));
        assert!(!back.will_save_change_to_key(Member::COLOR));

        // A whole new document that reads the same color: the column changes, the key does not.
        let whole = john.clone().change().set(
            Member::settings,
            Json(Settings {
                color: Some("black".into()),
                homepage: Some("37signals.com".into()),
            }),
        );
        assert!(whole.will_save_change_to(Member::settings));
        assert!(!whole.will_save_change_to_key(Member::COLOR));
        assert!(whole.will_save_change_to_key(Member::HOMEPAGE));

        // Nullifying the store.
        let none = john.change().set(Member::settings, None::<Json<Settings>>);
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
    let new = new.set(Member::settings, doc(Some("red")));
    assert!(new.will_save_change_to_key(Member::COLOR));
    // The column is now set, from NULL: the previous document is the empty one.
    assert_eq!(new.attribute_was_key(Member::COLOR), Some(None));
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
            .set(
                Member::settings,
                Json(Settings {
                    color: Some("black".into()),
                    homepage: Some("http://www.example.com".into()),
                }),
            )
            .update()
            .on(&db)
            .await
            .unwrap();
        let saved = john
            .change()
            .set(
                Member::settings,
                Json(Settings {
                    color: Some("red".into()),
                    homepage: Some("http://www.example.com".into()),
                }),
            )
            .update_saved()
            .on(&db)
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
            Some(Some("black".to_owned()))
        );
        // The column changed, so a key the write left alone reads its previous value.
        assert_eq!(
            saved.key_before_last_save(Member::HOMEPAGE),
            Some(Some("http://www.example.com".to_owned()))
        );
        // The other store was not written: Rails returns nil for `partner_name_before_last_save`.
        assert_eq!(saved.key_before_last_save(Member::PARTNER_NAME), None);
        // After the write the record is clean.
        let john = saved.into_record();
        assert_eq!(
            john.clone().change().attribute_change_key(Member::COLOR),
            None
        );

        // A prefixed key (`partner_name`) through the same API.
        let saved = john
            .change()
            .set(
                Member::spouse,
                Json(Spouse {
                    name: Some("Lena".into()),
                }),
            )
            .update_saved()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(
            saved.saved_key_change(Member::PARTNER_NAME),
            Some((Some("Dallas".to_owned()), Some("Lena".to_owned())))
        );
        let reloaded = Member::find(saved.id).on(&db).await.unwrap();
        assert_eq!(
            reloaded.spouse.map(|s| s.0.name),
            Some(Some("Lena".to_owned()))
        );
    }
}

// ---- filter_attributes ---------------------------------------------------------------

#[tokio::test]
async fn guide_model_filter_attributes() {
    for db in databases("at_model_filter").await {
        let login = Login::new()
            .set(Login::name, "David")
            .set(Login::password, "secret")
            .set(Login::auth_token, "abc")
            .create()
            .on(&db)
            .await
            .unwrap();
        let shown = format!("{login:?}");
        assert!(shown.contains("password: [FILTERED]"), "{shown}");
        assert!(shown.contains("auth_token: [FILTERED]"), "{shown}");
        assert!(shown.contains("name: Some(\"David\")"), "{shown}");
        assert!(
            !shown.contains("secret") && !shown.contains("abc"),
            "{shown}"
        );
        assert_eq!(shown.matches("[FILTERED]").count(), 2);
        // `{:#?}` is `pretty_print`: the same redaction.
        let pretty = format!("{login:#?}");
        assert!(pretty.contains("password: [FILTERED],"), "{pretty}");
        assert_eq!(pretty.matches("[FILTERED]").count(), 2);
        assert_eq!(login.attribute_for_inspect(Login::password), "[FILTERED]");
        assert_eq!(login.attribute_for_inspect(Login::name), "\"David\"");

        // NULL is never filtered.
        let empty = Login::new().create().on(&db).await.unwrap();
        let shown = format!("{empty:?}");
        assert!(shown.contains("password: None"), "{shown}");
        assert!(!shown.contains("[FILTERED]"), "{shown}");
        assert_eq!(empty.attribute_for_inspect(Login::password), "None");

        // `filter_attributes = []` on a model over the same table filters nothing.
        let open = OpenLogin::find(Id::new(1)).on(&db).await.unwrap();
        let shown = format!("{open:?}");
        assert!(shown.contains("password: Some(\"secret\")"), "{shown}");
        assert!(!shown.contains("[FILTERED]"), "{shown}");
    }
}

/// The process-wide default is one value: tests that set it take turns.
static DEFAULT: Mutex<()> = Mutex::new(());

fn plain(name: Option<&str>) -> Plain {
    Plain {
        id: Id::new(1),
        name: name.map(str::to_owned),
    }
}

#[test]
fn guide_default_filter_attributes() {
    let _turn = DEFAULT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let unfiltered = format!("{:?}", plain(Some("Ann")));
    assert!(unfiltered.contains("name: Some(\"Ann\")"));
    {
        // `ActiveRecord::Base.filter_attributes = [:name]`, by typed column.
        let _default = filter::set_default([AttrFilter::column(Plain::name)]);
        let shown = format!("{:?}", plain(Some("Ann")));
        assert!(shown.contains("name: [FILTERED]"), "{shown}");
        assert_eq!(shown.matches("[FILTERED]").count(), 1);
        // A model with its own list is not under the default.
        let own = Login {
            id: Id::new(1),
            name: Some("n".into()),
            password: None,
            auth_token: None,
        };
        assert!(format!("{own:?}").contains("name: Some(\"n\")"));
        // NULL is not filtered.
        assert!(format!("{:?}", plain(None)).contains("name: None"));
    }
    // Dropping the guard restores the earlier default (none).
    assert_eq!(format!("{:?}", plain(Some("Ann"))), unfiltered);
}

#[test]
fn guide_name_patterns_and_rewrites() {
    let _turn = DEFAULT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    // Rails string pattern: a partial match, ignoring case.
    {
        let _d = filter::set_default([AttrFilter::name_contains("N")]);
        assert!(format!("{:?}", plain(Some("Ann"))).contains("name: [FILTERED]"));
    }
    // Rails regexp pattern: any predicate over the name.
    {
        let _d = filter::set_default([AttrFilter::name_where(|name| name == "n")]);
        assert!(format!("{:?}", plain(Some("Ann"))).contains("name: Some(\"Ann\")"));
    }
    {
        let _d = filter::set_default([AttrFilter::name_where(|name| name.starts_with('n'))]);
        assert!(format!("{:?}", plain(Some("Ann"))).contains("name: [FILTERED]"));
    }
    // Rails proc pattern: rewrite the shown text of a typed column.
    {
        let _d = filter::set_default([AttrFilter::rewrite::<Plain>(|column, text| {
            if column.is(Plain::name) {
                text.chars().rev().collect()
            } else {
                text
            }
        })]);
        let shown = format!("{:?}", plain(Some("Ann")));
        assert!(shown.contains("name: \"nnA\""), "{shown}");
        assert!(format!("{:?}", plain(None)).contains("name: None"));
    }
}

#[test]
fn a_value_that_spells_the_mask_is_not_a_masked_value() {
    // `User.filter_attributes = ["auth"]`; `token: "[FILTERED]"` is a real value and stays quoted.
    let login = Login {
        id: Id::new(1),
        name: Some("[FILTERED]".into()),
        password: None,
        auth_token: Some("[FILTERED]".into()),
    };
    let shown = format!("{login:?}");
    assert!(shown.contains("auth_token: [FILTERED]"), "{shown}");
    assert!(shown.contains("name: Some(\"[FILTERED]\")"), "{shown}");
}

/// Rails `color_was` / `color_before_last_save` are `nil` when the store column is unchanged (D321).
#[tokio::test]
async fn key_was_is_none_when_the_store_column_is_unchanged() {
    for db in databases("at_key_was_none").await {
        let john = john(&db).await;
        // Changing another column leaves `settings` alone.
        let change = john.change().set(Member::name, "Jane");
        assert_eq!(change.attribute_was_key(Member::COLOR), None);
        let saved = change.update_saved().on(&db).await.unwrap();
        assert_eq!(saved.key_before_last_save(Member::COLOR), None);
        // Changing the document reads the previous one.
        let saved = saved
            .into_record()
            .change()
            .set(Member::settings, doc(Some("red")))
            .update_saved()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(
            saved.key_before_last_save(Member::COLOR),
            Some(Some("black".to_owned()))
        );
    }
}
