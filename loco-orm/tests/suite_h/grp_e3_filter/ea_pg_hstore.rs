//! PostgreSQL `hstore` (unit EA, D706): Rails `adapters/postgresql/hstore_test.rb`.
//!
//! A store is a typed `Hstore`; an `hstore[]` column is an `HstoreArray`. `store_accessor` over an
//! `hstore` is a typed `Key::hstore` projection. PostgreSQL runs when `ORM_PG_URL` is set;
//! SQLite refuses the value (D1030).
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use super::scratch;
use std::collections::BTreeMap;

use loco_orm::migrate::{Change, DumpOptions, Migrations, Migrator, Schema};
use loco_orm::pg::{CodedHstore, Hstore, HstoreArray, HstoreCodec};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Key;

#[model(table_name = "ea_hstores")]
pub struct Row {
    pub id: Id<Row>,
    pub tags: Option<Hstore>,
    pub payload: Option<HstoreArray>,
    pub settings: Option<Hstore>,
}

/// `store_accessor :settings, :language, :timezone`.
const LANGUAGE: Key<Row, Hstore, Option<String>> =
    Key::hstore(Row::settings, |h| h.get("language").map(str::to_owned));
const TIMEZONE: Key<Row, Hstore, Option<String>> =
    Key::hstore(Row::settings, |h| h.get("timezone").map(str::to_owned));

struct Step(fn(&mut Schema));
impl Change for Step {
    fn change(&self, s: &mut Schema) {
        (self.0)(s);
    }
}

async fn run(db: &Db, version: i64, f: fn(&mut Schema)) -> Result<()> {
    Migrator::new(db, Migrations::new().add(version, "step", Step(f)))
        .up()
        .await
        .map(|_| ())
}

/// The test's `setup`: `enable_extension!("hstore")` and the `hstores` table.
static LOCK: scratch::Serial = scratch::Serial::new("ea_pg_hstore_LOCK");

async fn setup() -> Option<(Db, scratch::SerialGuard)> {
    let guard = LOCK.lock().await;
    // The process schema, not `pg_test_url`: this test creates an extension (see `pg_test_url`).
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ea_pg_hstore: ORM_PG_URL is not set; the Postgres run is skipped");
        return None;
    };
    let db = Db::connect(&url).await.unwrap();
    for sql in [
        "DROP TABLE IF EXISTS ea_hstores",
        "DELETE FROM schema_migrations WHERE version >= 20241000000000",
    ] {
        // The migration table may not exist on a fresh database.
        let _ = raw::execute(sql).run().on(&db).await;
    }
    run(&db, 20_241_000_000_001, |s| {
        s.enable_extension("hstore");
        s.create_table("ea_hstores", |t| {
            t.id();
            t.hstore("tags").null().default_sql("''");
            t.hstore_array("payload").null();
            t.hstore("settings").null();
        });
    })
    .await
    .unwrap();
    Some((db, guard))
}

async fn teardown(db: &Db) {
    raw::execute("DROP TABLE IF EXISTS ea_hstores")
        .run()
        .on(db)
        .await
        .unwrap();
}

/// `assert_cycle`: create with the store, reload; then create empty, assign, save, reload.
async fn assert_cycle(db: &Db, hash: &Hstore) {
    let x = Row::new()
        .set(Row::tags, hash.clone())
        .create()
        .on(db)
        .await
        .unwrap();
    assert_eq!(
        Row::find(x.id).on(db).await.unwrap().tags.as_ref(),
        Some(hash)
    );
    let x = Row::new()
        .set(Row::tags, Hstore::new())
        .create()
        .on(db)
        .await
        .unwrap();
    let x = x
        .change()
        .set(Row::tags, hash.clone())
        .update()
        .on(db)
        .await
        .unwrap();
    assert_eq!(
        Row::find(x.id).on(db).await.unwrap().tags.as_ref(),
        Some(hash)
    );
}

/// `assert_array_cycle`.
async fn assert_array_cycle(db: &Db, array: &[Hstore]) {
    let want = HstoreArray::of(array.iter().cloned());
    let x = Row::new()
        .set(Row::payload, want.clone())
        .create()
        .on(db)
        .await
        .unwrap();
    assert_eq!(
        Row::find(x.id).on(db).await.unwrap().payload.as_ref(),
        Some(&want)
    );
    let x = Row::new()
        .set(Row::payload, HstoreArray::default())
        .create()
        .on(db)
        .await
        .unwrap();
    let x = x
        .change()
        .set(Row::payload, want.clone())
        .update()
        .on(db)
        .await
        .unwrap();
    assert_eq!(
        Row::find(x.id).on(db).await.unwrap().payload.as_ref(),
        Some(&want)
    );
}

fn h(pairs: &[(&str, &str)]) -> Hstore {
    pairs.iter().copied().collect()
}

#[tokio::test]
async fn extensions_and_column() {
    let Some((db, _guard)) = setup().await else {
        return;
    };
    let schema = db.schema();
    // test_hstore_included_in_extensions
    assert!(schema
        .extensions()
        .await
        .unwrap()
        .iter()
        // Qualified when it lives outside the test's own schema.
        .any(|e| e == "hstore" || e == "public.hstore"));
    // test_column: `:hstore`, sql_type "hstore", not an array.
    let col = schema.column("ea_hstores", "tags").await.unwrap().unwrap();
    assert_eq!(
        col.pg_kind(),
        Some(loco_orm::migrate::reflect::PgKind::Hstore)
    );
    assert_eq!(col.sql_type, "hstore");
    assert!(!col.array);
    let payload = schema
        .column("ea_hstores", "payload")
        .await
        .unwrap()
        .unwrap();
    assert!(payload.array);
    // test_disable_enable_hstore (force: :cascade drops the columns, restored by the schema load).
    assert!(schema.extension_enabled("hstore").await.unwrap());
    run(&db, 20_241_000_000_002, |s| {
        s.disable_extension_cascade("hstore");
    })
    .await
    .unwrap();
    assert!(!schema.extension_enabled("hstore").await.unwrap());
    run(&db, 20_241_000_000_003, |s| s.enable_extension("hstore"))
        .await
        .unwrap();
    assert!(schema.extension_enabled("hstore").await.unwrap());
    // `load_schema` after the cascade: the table is built again.
    teardown(&db).await;
    raw::execute("DELETE FROM schema_migrations WHERE version >= 20241000000000")
        .run()
        .on(&db)
        .await
        .unwrap();
    teardown(&db).await;
}

#[tokio::test]
async fn defaults_and_migrations() {
    let Some((db, _guard)) = setup().await else {
        return;
    };
    let schema = db.schema();
    // test_default: `add_column "hstores", "permissions", :hstore, default: '"users"=>"read", ..'`.
    run(&db, 20_241_000_000_010, |s| {
        s.add_column("ea_hstores", "permissions", |c| {
            c.hstore()
                .null()
                .default_sql("'\"users\"=>\"read\", \"articles\"=>\"write\"'");
        });
    })
    .await
    .unwrap();
    let blank = raw::execute("INSERT INTO ea_hstores (tags) VALUES (DEFAULT)");
    blank.run().on(&db).await.unwrap();
    let (users, articles) = raw::query::<(String, String)>(
        "SELECT permissions -> 'users', permissions -> 'articles' FROM ea_hstores LIMIT 1",
    )
    .one()
    .on(&db)
    .await
    .unwrap();
    assert_eq!((users.as_str(), articles.as_str()), ("read", "write"));
    // The store column's default is the empty store (`tags`, `default: ""`).
    let tags = Row::query().sole().on(&db).await.unwrap().tags;
    assert_eq!(tags, Some(Hstore::new()));
    // test_change_table_supports_hstore: a column added through change_table.
    run(&db, 20_241_000_000_011, |s| {
        s.change_table("ea_hstores", |t| {
            t.hstore("users").null().default_sql("''");
        });
    })
    .await
    .unwrap();
    let users = schema.column("ea_hstores", "users").await.unwrap().unwrap();
    assert_eq!(
        users.pg_kind(),
        Some(loco_orm::migrate::reflect::PgKind::Hstore)
    );
    // test_hstore_migration: add `keys` up, drop it down.
    let migrations = Migrations::new().add(
        20_241_000_000_012,
        "keys",
        Step(|s| {
            s.change_table("ea_hstores", |t| {
                t.hstore("keys").null();
            });
        }),
    );
    let migrator = Migrator::new(&db, migrations);
    migrator.up().await.unwrap();
    assert!(schema.column("ea_hstores", "keys").await.unwrap().is_some());
    migrator.down(1).await.unwrap();
    assert!(schema.column("ea_hstores", "keys").await.unwrap().is_none());
    teardown(&db).await;
}

#[tokio::test]
async fn type_cast_and_cycles() {
    let Some((db, _guard)) = setup().await else {
        return;
    };
    // test_type_cast_hstore: the text form reads as the store, and the empty text as `{}`.
    let one = raw::query::<(String,)>(r#"SELECT '"1"=>"2"'::hstore::text"#)
        .one()
        .on(&db)
        .await
        .unwrap()
        .0;
    assert_eq!(one, r#""1"=>"2""#);
    let r = Row::new()
        .set(Row::tags, h(&[("1", "2")]))
        .create()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(
        Row::find(r.id).on(&db).await.unwrap().tags,
        Some(h(&[("1", "2")]))
    );
    let empty = Row::new()
        .set(Row::tags, Hstore::new())
        .create()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(
        Row::find(empty.id).on(&db).await.unwrap().tags,
        Some(Hstore::new())
    );
    assert_cycle(&db, &Hstore::new().with_null("key")).await;
    assert_cycle(&db, &h(&[("c", "}"), ("\"a\"", "b \"a b")])).await;

    // test_spaces, test_commas, test_signs.
    assert_cycle(&db, &h(&[(" ", " ")])).await;
    assert_cycle(&db, &h(&[(",", "")])).await;
    assert_cycle(&db, &h(&[("=", ">")])).await;
    // test_various_null.
    assert_cycle(
        &db,
        &Hstore::new()
            .with_null("a")
            .with_null("b")
            .with("c", "NuLl")
            .with("null", "c"),
    )
    .await;
    // test_equal_signs, test_parse5, test_parse6, test_parse7.
    assert_cycle(&db, &h(&[("=a", "q=w")])).await;
    assert_cycle(&db, &h(&[("=a", "q=w")])).await;
    assert_cycle(&db, &h(&[("\"a", "q>w")])).await;
    assert_cycle(&db, &h(&[("\"a", "q\"w")])).await;
    // test_create, test_nil, test_quotes, test_whitespace.
    assert_cycle(&db, &h(&[("a", "b"), ("1", "2")])).await;
    assert_cycle(&db, &Hstore::new().with_null("a")).await;
    assert_cycle(&db, &h(&[("a", "b\"ar"), ("1\"foo", "2")])).await;
    assert_cycle(&db, &h(&[("a b", "b ar"), ("1\"foo", "2")])).await;
    // test_backslash.
    assert_cycle(&db, &h(&[("a\\b", "b\\ar"), ("1\"foo", "2")])).await;
    assert_cycle(&db, &h(&[("a\\\"", "b\\ar"), ("1\"foo", "2")])).await;
    assert_cycle(&db, &h(&[("a\\", "bar\\"), ("1\"foo", "2")])).await;
    // test_comma, test_arrow, test_quoting_special_characters, test_multiline.
    assert_cycle(&db, &h(&[("a, b", "bar"), ("1\"foo", "2")])).await;
    assert_cycle(&db, &h(&[("a=>b", "bar"), ("1\"foo", "2")])).await;
    assert_cycle(&db, &h(&[("ca", "cà"), ("ac", "àc")])).await;
    assert_cycle(&db, &h(&[("a\nb", "c\nd")])).await;
    teardown(&db).await;
}

#[tokio::test]
async fn arrays_and_selects() {
    let Some((db, _guard)) = setup().await else {
        return;
    };
    // test_array_cycle, ..._with_quotes, ..._with_commas, ..._with_array_delimiters,
    // ..._with_null_strings, test_contains_nils.
    assert_array_cycle(
        &db,
        &[
            h(&[("AA", "BB"), ("CC", "DD")]),
            Hstore::new().with_null("AA"),
        ],
    )
    .await;
    assert_array_cycle(
        &db,
        &[h(&[("this has", "some \"s that need to be escaped\"")])],
    )
    .await;
    assert_array_cycle(&db, &[h(&[("this,has", "many,values")])]).await;
    assert_array_cycle(&db, &[h(&[("{", "}")])]).await;
    assert_array_cycle(&db, &[h(&[("NULL", "NULL")])]).await;
    assert_array_cycle(&db, &[Hstore::new().with_null("NULL")]).await;

    raw::execute("DELETE FROM ea_hstores")
        .run()
        .on(&db)
        .await
        .unwrap();
    // test_rewrite: a stored `1=>2` is replaced by a store with a quote in its key.
    raw::execute("INSERT INTO ea_hstores (tags) VALUES ('1=>2')")
        .run()
        .on(&db)
        .await
        .unwrap();
    let x = Row::query().sole().on(&db).await.unwrap();
    // test_select
    assert_eq!(x.tags, Some(h(&[("1", "2")])));
    let saved = x
        .change()
        .set(Row::tags, h(&[("\"a'", "b")]))
        .update()
        .on(&db)
        .await;
    assert!(saved.is_ok());
    // test_select_multikey
    raw::execute("DELETE FROM ea_hstores")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("INSERT INTO ea_hstores (tags) VALUES ('1=>2,2=>3')")
        .run()
        .on(&db)
        .await
        .unwrap();
    let x = Row::query().sole().on(&db).await.unwrap();
    assert_eq!(x.tags, Some(h(&[("1", "2"), ("2", "3")])));
    teardown(&db).await;
}

#[tokio::test]
async fn store_accessors_and_dirty() {
    let Some((db, _guard)) = setup().await else {
        return;
    };
    let settings = h(&[("language", "fr"), ("timezone", "GMT")]);
    // test_with_store_accessors.
    Row::new()
        .set(Row::settings, settings.clone())
        .create()
        .on(&db)
        .await
        .unwrap();
    let x = Row::query().sole().on(&db).await.unwrap();
    let doc = x.settings.clone().unwrap();
    assert_eq!(
        (doc.get("language"), doc.get("timezone")),
        (Some("fr"), Some("GMT"))
    );
    let doc = doc.with("language", "de");
    let x = x
        .change()
        .set(Row::settings, doc)
        .update()
        .on(&db)
        .await
        .unwrap();
    let x = Row::find(x.id).on(&db).await.unwrap();
    let doc = x.settings.clone().unwrap();
    assert_eq!(
        (doc.get("language"), doc.get("timezone")),
        (Some("de"), Some("GMT"))
    );
    // test_duplication_with_store_accessors: a clone reads the same keys.
    let dup = x.clone();
    assert_eq!(dup.settings.unwrap().get("timezone"), Some("GMT"));

    // test_changes_with_store_accessors.
    raw::execute("DELETE FROM ea_hstores")
        .run()
        .on(&db)
        .await
        .unwrap();
    let blank = Row::new().create().on(&db).await.unwrap();
    let fresh = Row::find(blank.id)
        .on(&db)
        .await
        .unwrap()
        .change()
        .set(Row::settings, h(&[("language", "de")]));
    assert!(fresh.will_save_change_to_key(LANGUAGE));
    assert_eq!(fresh.attribute_was_key(LANGUAGE), Some(None));
    assert_eq!(
        fresh.attribute_change_key(LANGUAGE),
        Some((None, Some("de".to_owned())))
    );
    let created = Row::new()
        .set(Row::settings, h(&[("language", "de")]))
        .create()
        .on(&db)
        .await
        .unwrap();
    let cleared = Row::find(created.id)
        .on(&db)
        .await
        .unwrap()
        .change()
        .set(Row::settings, Hstore::new());
    assert!(cleared.will_save_change_to_key(LANGUAGE));
    assert_eq!(
        cleared.attribute_was_key(LANGUAGE),
        Some(Some("de".to_owned()))
    );
    assert_eq!(
        cleared.attribute_change_key(LANGUAGE),
        Some((Some("de".to_owned()), None))
    );
    assert!(!cleared.will_save_change_to_key(TIMEZONE));
    let _ = x;

    // test_changes_in_place: edit the loaded store, save, reload; nothing is left changed.
    let row = Row::new()
        .set(Row::settings, h(&[("one", "two")]))
        .create()
        .on(&db)
        .await
        .unwrap();
    let edited = row.settings.clone().unwrap().with("three", "four");
    let row = row
        .change()
        .set(Row::settings, edited)
        .update()
        .on(&db)
        .await
        .unwrap();
    let row = Row::find(row.id).on(&db).await.unwrap();
    assert_eq!(row.settings.as_ref().unwrap().get("three"), Some("four"));
    assert!(!row.clone().change().has_changes_to_save());

    // test_dirty_from_user_equal: the same keys in another order is not a change.
    let row = Row::new()
        .set(
            Row::settings,
            h(&[("alongkey", "anything"), ("key", "value")]),
        )
        .create()
        .on(&db)
        .await
        .unwrap();
    let same = row.clone().change().set(
        Row::settings,
        h(&[("key", "value"), ("alongkey", "anything")]),
    );
    assert!(!same.has_changes_to_save());
    // test_hstore_dirty_from_database_equal.
    let loaded = Row::find(row.id).on(&db).await.unwrap();
    let same = loaded.clone().change().set(
        Row::settings,
        h(&[("alongkey", "anything"), ("key", "value")]),
    );
    assert!(!same.has_changes_to_save());
    teardown(&db).await;
}

#[tokio::test]
async fn schema_dump_shorthand() {
    let Some((db, _guard)) = setup().await else {
        return;
    };
    // test_schema_dump_with_shorthand: `t.hstore "tags", default: {}`.
    let dump = db
        .dump_schema(&DumpOptions::new().only(&["ea_hstores"]))
        .await
        .unwrap()
        .render();
    let line = dump
        .lines()
        .find(|l| l.contains("t.hstore(\"tags\""))
        .unwrap_or_else(|| panic!("no tags column in {dump}"));
    assert!(line.contains("default"), "{line}");
    assert!(
        dump.contains("s.enable_extension(\"hstore\")")
            || dump.contains("s.enable_extension(\"public.hstore\")"),
        "{dump}"
    );
    teardown(&db).await;
}

/// `Hstore.new tags: {"bool" => true, "number" => 5}`: the typed setter takes anything `ToString`.
#[tokio::test]
async fn cast_value_on_write() {
    let Some((db, _guard)) = setup().await else {
        return;
    };
    // test_cast_value_on_write.
    let cast = Hstore::from_iter([("bool", true)]).merge(Hstore::from_iter([("number", 5)]));
    assert_eq!(cast, h(&[("bool", "true"), ("number", "5")]));
    let x = Row::new()
        .set(Row::tags, cast.clone())
        .create()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(x.tags.as_ref(), Some(&cast));
    assert_eq!(Row::find(x.id).on(&db).await.unwrap().tags, Some(cast));
    teardown(&db).await;
}

/// A store that survives a serde round trip, with the `store_accessor` keys still reading and
/// tracking changes on the restored value.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
struct Snapshot {
    id: i64,
    settings: Option<Hstore>,
}

#[tokio::test]
async fn yaml_round_trip_with_store_accessors() {
    let Some((db, _guard)) = setup().await else {
        return;
    };
    // test_yaml_round_trip_with_store_accessors: dump the record, load it, read the accessors.
    let x = Row::new()
        .set(Row::settings, h(&[("language", "fr"), ("timezone", "GMT")]))
        .create()
        .on(&db)
        .await
        .unwrap();
    let before = Snapshot {
        id: *x.id.get(),
        settings: x.settings.clone(),
    };
    let json = serde_json::to_string(&before).unwrap();
    let after: Snapshot = serde_json::from_str(&json).unwrap();
    assert_eq!(after, before);
    let doc = after.settings.clone().unwrap();
    assert_eq!(
        (doc.get("language"), doc.get("timezone")),
        (Some("fr"), Some("GMT"))
    );
    // The accessors still track changes made through the restored store.
    let fresh = Row::find(x.id).on(&db).await.unwrap();
    let changed = fresh
        .change()
        .set(Row::settings, doc.with("language", "de"));
    assert!(changed.will_save_change_to_key(LANGUAGE));
    assert!(!changed.will_save_change_to_key(TIMEZONE));
    teardown(&db).await;
}

/// `TagCollection`: Rails' `serialize :tags, coder: TagCollection` over an hstore column.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct TagCollection(BTreeMap<String, String>);

impl TagCollection {
    fn new(pairs: &[(&str, &str)]) -> Self {
        Self(
            pairs
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect(),
        )
    }
    const fn to_hash(&self) -> &BTreeMap<String, String> {
        &self.0
    }
}

/// The coder: `dump` writes the hash as an hstore, `load` wraps the stored one.
pub struct TagCoder;
impl HstoreCodec for TagCoder {
    type Value = TagCollection;
    fn dump(value: &TagCollection) -> Hstore {
        value.0.clone().into_iter().collect()
    }
    fn load(store: Hstore) -> TagCollection {
        TagCollection(
            store
                .0
                .into_iter()
                .filter_map(|(k, v)| v.map(|v| (k, v)))
                .collect(),
        )
    }
}

fn coded(pairs: &[(&str, &str)]) -> CodedHstore<TagCoder> {
    CodedHstore(TagCollection::new(pairs))
}

#[model(table_name = "ea_hstores")]
pub struct HstoreWithSerialize {
    pub id: Id<HstoreWithSerialize>,
    pub tags: Option<CodedHstore<TagCoder>>,
}

#[tokio::test]
async fn hstore_with_serialized_attributes() {
    let Some((db, _guard)) = setup().await else {
        return;
    };
    // test_hstore_with_serialized_attributes.
    HstoreWithSerialize::new()
        .set(HstoreWithSerialize::tags, coded(&[("one", "two")]))
        .create()
        .on(&db)
        .await
        .unwrap();
    let x = HstoreWithSerialize::query().sole().on(&db).await.unwrap();
    assert_eq!(
        x.tags.as_ref().unwrap().0.to_hash(),
        coded(&[("one", "two")]).0.to_hash()
    );
    let x = x
        .change()
        .set(HstoreWithSerialize::tags, coded(&[("three", "four")]))
        .update()
        .on(&db)
        .await
        .unwrap();
    let x = HstoreWithSerialize::find(x.id).on(&db).await.unwrap();
    assert_eq!(
        x.tags.unwrap().0.to_hash(),
        coded(&[("three", "four")]).0.to_hash()
    );
    teardown(&db).await;
}

#[tokio::test]
async fn clone_hstore_with_serialized_attributes() {
    let Some((db, _guard)) = setup().await else {
        return;
    };
    // test_clone_hstore_with_serialized_attributes: `record.dup.tags.to_hash`.
    let x = HstoreWithSerialize::new()
        .set(HstoreWithSerialize::tags, coded(&[("one", "two")]))
        .create()
        .on(&db)
        .await
        .unwrap();
    let record = HstoreWithSerialize::find(x.id).on(&db).await.unwrap();
    let dup = record.clone();
    assert_eq!(
        dup.tags.unwrap().0.to_hash(),
        &BTreeMap::from([("one".to_owned(), "two".to_owned())])
    );
    teardown(&db).await;
}

#[tokio::test]
async fn sqlite_refuses() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    raw::execute(
        "CREATE TABLE ea_hstores (id INTEGER PRIMARY KEY AUTOINCREMENT, tags TEXT, payload TEXT, settings TEXT)",
    )
    .run().on(&db)
    .await
    .unwrap();
    assert!(Row::new()
        .set(Row::tags, Hstore::new())
        .create()
        .on(&db)
        .await
        .is_err());
}
