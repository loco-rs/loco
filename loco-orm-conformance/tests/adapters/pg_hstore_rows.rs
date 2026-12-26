//! `adapters/postgresql/hstore_test.rb` (D2745): the hstore column through `Hstore` / `HstoreArray`: `assert_cycle`
//! (a hash written, read back, then written over an empty store), the text parser, defaults, dirty tracking on the
//! store column, store accessors by key, the extension and the schema dump.
use std::collections::BTreeMap;

use loco_orm::pg::{Hstore, HstoreArray};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::write::tracked::Tracked;
use loco_orm::Key;
use loco_orm_conformance::mig::{Mig, Sym};
use loco_orm_conformance::oracle::{
    check_held, check_match, known_gap, rails_skipped, Dialect as TestDialect,
};
use loco_orm_conformance::prelude::*;

/// `PostgresqlHstoreTest::Hstore` over `hstores`.
#[model(table_name = "hstores")]
pub struct HstoreRow {
    pub id: Id<HstoreRow>,
    pub tags: Option<Hstore>,
    pub payload: Option<HstoreArray>,
    pub settings: Option<Hstore>,
}

const SETUP: [&str; 2] = [
    "CREATE EXTENSION IF NOT EXISTS hstore",
    "CREATE TABLE hstores (id serial PRIMARY KEY, tags hstore DEFAULT '', payload hstore[], settings hstore)",
];

/// `setup`: the extension and `hstores(tags, payload, settings)` in a database of the test's own.
async fn setup() -> Cx {
    let cx = Cx::isolated(&[]).await;
    for sql in SETUP {
        raw::execute(sql)
            .run()
            .on(cx.db())
            .await
            .unwrap_or_else(|e| panic!("{sql}: {e}"));
    }
    cx
}

/// A hash with `nil` values, as pairs.
fn store(pairs: &[(&str, Option<&str>)]) -> Hstore {
    let mut out = Hstore::new();
    for (k, v) in pairs {
        out = match v {
            Some(v) => out.with(k, v),
            None => out.with_null(k),
        };
    }
    out
}

/// A Hash as Rails prints it.
fn as_hash(store: &Hstore) -> serde_json::Value {
    serde_json::json!(store.0.iter().collect::<BTreeMap<_, _>>())
}

fn as_hashes(array: &HstoreArray) -> serde_json::Value {
    serde_json::Value::Array(
        array
            .0
            .iter()
            .map(|s| s.as_ref().map_or(serde_json::Value::Null, as_hash))
            .collect(),
    )
}

/// `assert_cycle(hash)`: created, reloaded; then created empty, assigned, saved, reloaded. `n` numbers the call.
async fn assert_cycle(db: &Db, pairs: &[(&str, Option<&str>)], n: usize) {
    let hash = store(pairs);
    let x = HstoreRow::new()
        .set(HstoreRow::tags, Some(hash.clone()))
        .create()
        .on(db)
        .await
        .unwrap();
    let x = HstoreRow::find(x.id).on(db).await.unwrap();
    check(
        &format!("L371#{n}"),
        &as_hash(&x.tags.clone().unwrap_or_default()),
    );
    let x = HstoreRow::new()
        .set(HstoreRow::tags, Some(Hstore::new()))
        .create()
        .on(db)
        .await
        .unwrap();
    let x = x
        .change()
        .set(HstoreRow::tags, Some(hash))
        .update()
        .on(db)
        .await
        .unwrap();
    let x = HstoreRow::find(x.id).on(db).await.unwrap();
    check(&format!("L378#{n}"), &as_hash(&x.tags.unwrap_or_default()));
}

/// `assert_array_cycle(array)`.
async fn assert_array_cycle(db: &Db, array: &[Option<Hstore>]) {
    let value = HstoreArray(array.to_vec());
    let x = HstoreRow::new()
        .set(HstoreRow::payload, Some(value.clone()))
        .create()
        .on(db)
        .await
        .unwrap();
    let x = HstoreRow::find(x.id).on(db).await.unwrap();
    check("L357#0", &as_hashes(&x.payload.unwrap_or_default()));
    let x = HstoreRow::new()
        .set(HstoreRow::payload, Some(HstoreArray::default()))
        .create()
        .on(db)
        .await
        .unwrap();
    let x = x
        .change()
        .set(HstoreRow::payload, Some(value))
        .update()
        .on(db)
        .await
        .unwrap();
    let x = HstoreRow::find(x.id).on(db).await.unwrap();
    check("L364#0", &as_hashes(&x.payload.unwrap_or_default()));
}

macro_rules! cycle_test {
    ($name:ident, $($pairs:expr),+ $(,)?) => {
        #[tokio::test]
        async fn $name() {
            if rails_skipped() {
                return;
            }
            let cx = setup().await;
            let mut n = 0;
            $( assert_cycle(cx.db(), $pairs, n).await; n += 1; )+
            let _ = n;
        }
    };
}

cycle_test!(
    adapters__postgresql__hstore__test_spaces,
    &[(" ", Some(" "))]
);
cycle_test!(
    adapters__postgresql__hstore__test_commas,
    &[(",", Some(""))]
);
cycle_test!(
    adapters__postgresql__hstore__test_signs,
    &[("=", Some(">"))]
);
cycle_test!(
    adapters__postgresql__hstore__test_various_null,
    &[
        ("a", None),
        ("b", None),
        ("c", Some("NuLl")),
        ("null", Some("c"))
    ]
);
cycle_test!(
    adapters__postgresql__hstore__test_equal_signs,
    &[("=a", Some("q=w"))]
);
cycle_test!(
    adapters__postgresql__hstore__test_parse5,
    &[("=a", Some("q=w"))]
);
cycle_test!(
    adapters__postgresql__hstore__test_parse6,
    &[("\"a", Some("q>w"))]
);
cycle_test!(
    adapters__postgresql__hstore__test_parse7,
    &[("\"a", Some("q\"w"))]
);
cycle_test!(
    adapters__postgresql__hstore__test_create,
    &[("a", Some("b")), ("1", Some("2"))]
);
cycle_test!(adapters__postgresql__hstore__test_nil, &[("a", None)]);
cycle_test!(
    adapters__postgresql__hstore__test_quotes,
    &[("a", Some("b\"ar")), ("1\"foo", Some("2"))]
);
cycle_test!(
    adapters__postgresql__hstore__test_whitespace,
    &[("a b", Some("b ar")), ("1\"foo", Some("2"))]
);
cycle_test!(
    adapters__postgresql__hstore__test_backslash,
    &[("a\\b", Some("b\\ar")), ("1\"foo", Some("2"))],
    &[("a\\\"", Some("b\\ar")), ("1\"foo", Some("2"))],
    &[("a\\", Some("bar\\")), ("1\"foo", Some("2"))]
);
cycle_test!(
    adapters__postgresql__hstore__test_comma,
    &[("a, b", Some("bar")), ("1\"foo", Some("2"))]
);
cycle_test!(
    adapters__postgresql__hstore__test_arrow,
    &[("a=>b", Some("bar")), ("1\"foo", Some("2"))]
);
cycle_test!(
    adapters__postgresql__hstore__test_quoting_special_characters,
    &[("ca", Some("cà")), ("ac", Some("àc"))]
);
cycle_test!(
    adapters__postgresql__hstore__test_multiline,
    &[("a\nb", Some("c\nd"))]
);

macro_rules! array_cycle_test {
    ($name:ident, $array:expr) => {
        #[tokio::test]
        async fn $name() {
            if rails_skipped() {
                return;
            }
            let cx = setup().await;
            assert_array_cycle(cx.db(), &$array).await;
        }
    };
}

array_cycle_test!(
    adapters__postgresql__hstore__test_array_cycle,
    [
        Some(store(&[("AA", Some("BB")), ("CC", Some("DD"))])),
        Some(store(&[("AA", None)]))
    ]
);
array_cycle_test!(
    adapters__postgresql__hstore__test_array_strings_with_quotes,
    [Some(store(&[(
        "this has",
        Some("some \"s that need to be escaped\"")
    )]))]
);
array_cycle_test!(
    adapters__postgresql__hstore__test_array_strings_with_commas,
    [Some(store(&[("this,has", Some("many,values"))]))]
);
array_cycle_test!(
    adapters__postgresql__hstore__test_array_strings_with_array_delimiters,
    [Some(store(&[("{", Some("}"))]))]
);
array_cycle_test!(
    adapters__postgresql__hstore__test_array_strings_with_null_strings,
    [Some(store(&[("NULL", Some("NULL"))]))]
);
array_cycle_test!(
    adapters__postgresql__hstore__test_contains_nils,
    [Some(store(&[("NULL", None)]))]
);

#[tokio::test]
async fn adapters__postgresql__hstore__test_type_cast_hstore() {
    if rails_skipped() {
        return;
    }
    let cx = setup().await;
    check(
        "L112",
        &as_hash(&Hstore::from_text("\"1\"=>\"2\"").unwrap()),
    );
    check("L113", &as_hash(&Hstore::from_text("").unwrap()));
    assert_cycle(cx.db(), &[("key", None)], 0).await;
    assert_cycle(cx.db(), &[("c", Some("}")), ("\"a\"", Some("b \"a b"))], 1).await;
}

#[tokio::test]
async fn adapters__postgresql__hstore__test_rewrite() {
    if rails_skipped() {
        return;
    }
    let cx = setup().await;
    raw::execute("insert into hstores (tags) VALUES ('1=>2')")
        .run()
        .on(cx.db())
        .await
        .unwrap();
    let x = HstoreRow::query().sole().on(cx.db()).await.unwrap();
    let saved = x
        .change()
        .set(HstoreRow::tags, Some(store(&[("\"a'", Some("b"))])))
        .update()
        .on(cx.db())
        .await;
    check("L238", &saved.is_ok());
}

#[tokio::test]
async fn adapters__postgresql__hstore__test_select() {
    if rails_skipped() {
        return;
    }
    let cx = setup().await;
    raw::execute("insert into hstores (tags) VALUES ('1=>2')")
        .run()
        .on(cx.db())
        .await
        .unwrap();
    let x = HstoreRow::query().sole().on(cx.db()).await.unwrap();
    check("L244", &as_hash(&x.tags.unwrap_or_default()));
}

#[tokio::test]
async fn adapters__postgresql__hstore__test_select_multikey() {
    if rails_skipped() {
        return;
    }
    let cx = setup().await;
    raw::execute("insert into hstores (tags) VALUES ('1=>2,2=>3')")
        .run()
        .on(cx.db())
        .await
        .unwrap();
    let x = HstoreRow::query().sole().on(cx.db()).await.unwrap();
    check("L274", &as_hash(&x.tags.unwrap_or_default()));
}

// ---- the column ---------------------------------------------------------------------------------------------

async fn tags_column(cx: &Cx) -> loco_orm::reflect::DbColumn {
    cx.db()
        .schema()
        .columns("hstores")
        .await
        .unwrap()
        .into_iter()
        .find(|c| c.name == "tags")
        .unwrap()
}

#[tokio::test]
async fn adapters__postgresql__hstore__test_column() {
    if rails_skipped() {
        return;
    }
    let cx = setup().await;
    let column = tags_column(&cx).await;
    check("L54", &Sym::new(&column.rails_type()));
    check("L55", &column.sql_type);
    check_held("L56", &["refute_predicate"], !column.array);
    // `@type.binary?`: an hstore is text, not a binary type.
    check_held(
        "L58",
        &["refute_predicate"],
        column.rails_type() != "binary",
    );
}

/// `hstores` with the column `test_default` adds.
#[model(table_name = "hstores")]
pub struct PermissionsRow {
    pub id: Id<PermissionsRow>,
    #[column(default)]
    pub permissions: Option<Hstore>,
}

#[tokio::test]
async fn adapters__postgresql__hstore__test_default() {
    if rails_skipped() {
        return;
    }
    if known_gap(TestDialect::Postgres, "document-default-of-a-new-record") {
        return;
    }
    let cx = setup().await;
    raw::execute(
        "ALTER TABLE hstores ADD COLUMN permissions hstore DEFAULT '\"users\"=>\"read\", \"articles\"=>\"write\"'",
    )
    .run().on(cx.db())
    .await
    .unwrap();
    let column = cx
        .db()
        .schema()
        .columns("hstores")
        .await
        .unwrap()
        .into_iter()
        .find(|c| c.name == "permissions")
        .unwrap();
    // `column_defaults["permissions"]`: the default text, read as an hstore.
    let default = Hstore::from_text(column.default_text().unwrap_or_default()).unwrap();
    check("L65", &as_hash(&default));
    let new = PermissionsRow::new().new_record(cx.db()).await.unwrap();
    check(
        "L66",
        &new.get(PermissionsRow::permissions).as_ref().map(as_hash),
    );
}

#[tokio::test]
async fn adapters__postgresql__hstore__test_hstore_included_in_extensions() {
    if rails_skipped() {
        return;
    }
    let cx = setup().await;
    let extensions = cx.db().schema().extensions().await;
    check_held("L38", &["assert_respond_to"], extensions.is_ok());
    check_match(
        "L39",
        &extensions.unwrap_or_default().join("\n"),
        r"(?m)^hstore$",
    );
}

#[tokio::test]
async fn adapters__postgresql__hstore__test_disable_enable_hstore() {
    async fn enabled(m: &Mig) -> bool {
        m.db().schema().extension_enabled("hstore").await.unwrap()
    }
    if rails_skipped() {
        return;
    }
    let mut m = mig_setup().await;
    check("L43", &enabled(&m).await);
    m.apply(|s| s.disable_extension_cascade("hstore"))
        .await
        .unwrap();
    check("L45", &enabled(&m).await);
    m.apply(|s| s.enable_extension("hstore")).await.unwrap();
    check("L47", &enabled(&m).await);
    m.execute("DROP TABLE hstores").await.unwrap();
}

// ---- schema changes through the migration builder --------------------------------------------------------

/// `hstore` in the scratch schema, which is the whole search path: an install another test left
/// in `public` is dropped first, since `IF NOT EXISTS` would keep it there out of sight.
async fn mig_setup() -> Mig {
    let mut m = Mig::new().await;
    for sql in [
        "DROP EXTENSION IF EXISTS hstore CASCADE",
        "CREATE EXTENSION hstore",
        "DROP TABLE IF EXISTS hstores",
    ] {
        m.execute(sql).await.unwrap();
    }
    m.apply(|s| {
        s.create_table("hstores", |t| {
            t.id();
            t.hstore("tags").default_sql("''").null();
            t.hstore_array("payload").null();
            t.hstore("settings").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("hstores: {e}"));
    m
}

async fn column_names(m: &Mig) -> Vec<String> {
    m.db()
        .schema()
        .columns("hstores")
        .await
        .unwrap()
        .into_iter()
        .map(|c| c.name)
        .collect()
}

#[tokio::test]
async fn adapters__postgresql__hstore__test_change_table_supports_hstore() {
    if rails_skipped() {
        return;
    }
    let mut m = mig_setup().await;
    m.apply(|s| {
        s.change_table("hstores", |t| {
            t.hstore("users").default_sql("''").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("change_table: {e}"));
    let column = m
        .db()
        .schema()
        .columns("hstores")
        .await
        .unwrap()
        .into_iter()
        .find(|c| c.name == "users")
        .unwrap();
    check("L78", &Sym::new(&column.rails_type()));
    m.execute("DROP TABLE hstores").await.unwrap();
}

#[tokio::test]
async fn adapters__postgresql__hstore__test_hstore_migration() {
    if rails_skipped() {
        return;
    }
    let mut m = mig_setup().await;
    m.apply(|s| {
        s.change_table("hstores", |t| {
            t.hstore("keys").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("up: {e}"));
    check_match("L97", &column_names(&m).await.join("\n"), r"(?m)^keys$");
    // `migrate(:down)`: the same change, reversed.
    m.revert_last()
        .await
        .unwrap_or_else(|e| panic!("down: {e}"));
    check_match("L99", &column_names(&m).await.join("\n"), r"(?m)^keys$");
    m.execute("DROP TABLE hstores").await.unwrap();
}

#[tokio::test]
async fn adapters__postgresql__hstore__test_schema_dump_with_shorthand() {
    if rails_skipped() {
        return;
    }
    let m = mig_setup().await;
    let out = m
        .db()
        .dump_schema(&loco_orm::migrate::DumpOptions::new().only(&["hstores"]))
        .await
        .unwrap()
        .render();
    // The empty default itself, as the column has it.
    check_match(
        "L345",
        &out,
        r#"t\.hstore\("tags"\)[^\n]*\.default_sql\("''"\)"#,
    );
    m.execute("DROP TABLE hstores").await.unwrap();
}

// ---- store accessors over the settings column --------------------------------------------------------------

/// `store_accessor :settings, :language, :timezone`.
const LANGUAGE: Key<HstoreRow, Hstore, Option<String>> = Key::hstore(HstoreRow::settings, |h| {
    h.get("language").map(str::to_owned)
});

/// A key read from the document, by name.
#[allow(
    clippy::ref_option,
    reason = "the helper is called with `&row.column` at every call site; `Option<&T>` would need `.as_ref()` at each"
)]
fn key(settings: &Option<Hstore>, name: &str) -> Option<String> {
    settings
        .as_ref()
        .and_then(|s| s.get(name))
        .map(str::to_owned)
}

fn lang_tz(language: &str, timezone: &str) -> Hstore {
    Hstore::new()
        .with("language", language)
        .with("timezone", timezone)
}

#[tokio::test]
async fn adapters__postgresql__hstore__test_with_store_accessors() {
    if rails_skipped() {
        return;
    }
    let cx = setup().await;
    let db = cx.db();
    let x = HstoreRow::new().set(HstoreRow::settings, Some(lang_tz("fr", "GMT")));
    let draft = x.attribute(HstoreRow::settings);
    check("L120", &key(&draft, "language"));
    check("L121", &key(&draft, "timezone"));
    x.create().on(db).await.unwrap();
    let x = HstoreRow::query().sole().on(db).await.unwrap();
    check("L125", &key(&x.settings, "language"));
    check("L126", &key(&x.settings, "timezone"));
    // `x.language = "de"`: one key of the loaded store.
    let settings = x.settings.clone().unwrap().with("language", "de");
    x.change()
        .set(HstoreRow::settings, Some(settings))
        .update()
        .on(db)
        .await
        .unwrap();
    let x = HstoreRow::query().sole().on(db).await.unwrap();
    check("L132", &key(&x.settings, "language"));
    check("L133", &key(&x.settings, "timezone"));
}

#[tokio::test]
async fn adapters__postgresql__hstore__test_duplication_with_store_accessors() {
    if rails_skipped() {
        return;
    }
    let _cx = setup().await;
    let x = HstoreRow::new().set(HstoreRow::settings, Some(lang_tz("fr", "GMT")));
    check("L138", &key(&x.attribute(HstoreRow::settings), "language"));
    check("L139", &key(&x.attribute(HstoreRow::settings), "timezone"));
    let y = x.clone();
    check("L142", &key(&y.attribute(HstoreRow::settings), "language"));
    check("L143", &key(&y.attribute(HstoreRow::settings), "timezone"));
}

/// `YAML.dump(x)` then load: the `settings` store of a record survives a YAML round trip.
#[tokio::test]
async fn adapters__postgresql__hstore__test_yaml_round_trip_with_store_accessors() {
    if rails_skipped() {
        return;
    }
    let _cx = setup().await;
    let x = HstoreRow::new().set(HstoreRow::settings, Some(lang_tz("fr", "GMT")));
    let settings = x.attribute(HstoreRow::settings);
    check("L148", &key(&settings, "language"));
    check("L149", &key(&settings, "timezone"));
    let payload = serde_yaml::to_string(&settings).expect("dump");
    let y: Option<Hstore> = serde_yaml::from_str(&payload).expect("load");
    check("L153", &key(&y, "language"));
    check("L154", &key(&y, "timezone"));
}

#[tokio::test]
async fn adapters__postgresql__hstore__test_changes_with_store_accessors() {
    if rails_skipped() {
        return;
    }
    let cx = setup().await;
    let db = cx.db();
    let x = HstoreRow::new().set(
        HstoreRow::settings,
        Some(Hstore::new().with("language", "de")),
    );
    check("L159", &x.will_save_change_to_key(LANGUAGE));
    check("L160", &x.attribute_was_key(LANGUAGE).flatten());
    check("L161", &x.attribute_change_key(LANGUAGE));
    let saved = x.create().on(db).await.unwrap();
    check("L164", &saved.change().will_save_change_to_key(LANGUAGE));
    let x = HstoreRow::find(saved.id).on(db).await.unwrap();
    let x = x.change().set(HstoreRow::settings, None);
    check("L168", &x.will_save_change_to_key(LANGUAGE));
    check("L169", &x.attribute_was_key(LANGUAGE).flatten());
    check("L170", &x.attribute_change_key(LANGUAGE));
}

#[tokio::test]
async fn adapters__postgresql__hstore__test_changes_in_place() {
    if rails_skipped() {
        return;
    }
    let cx = setup().await;
    let db = cx.db();
    let hstore = HstoreRow::new()
        .set(HstoreRow::settings, Some(Hstore::new().with("one", "two")))
        .create()
        .on(db)
        .await
        .unwrap();
    // `hstore.settings["three"] = "four"; hstore.save!`: the store is edited in place, and the save writes what differs.
    let mut hstore = Tracked::new(hstore);
    let store = hstore.settings.as_mut().unwrap();
    store.0.insert("three".into(), Some("four".into()));
    let edited = hstore.changed().then(|| hstore.settings.clone()).flatten();
    let hstore = hstore
        .original()
        .change()
        .set(HstoreRow::settings, edited)
        .update()
        .on(db)
        .await
        .unwrap();
    let hstore = Tracked::new(HstoreRow::find(hstore.id).on(db).await.unwrap());
    check("L179", &key(&hstore.settings, "three"));
    check_held("L180", &["refute_predicate"], !hstore.changed());
}

#[tokio::test]
async fn adapters__postgresql__hstore__test_dirty_from_user_equal() {
    if rails_skipped() {
        return;
    }
    let cx = setup().await;
    let db = cx.db();
    let settings = Hstore::new()
        .with("alongkey", "anything")
        .with("key", "value");
    let hstore = HstoreRow::new()
        .set(HstoreRow::settings, Some(settings.clone()))
        .create()
        .on(db)
        .await
        .unwrap();
    // The same pairs, assigned in the other order.
    let again = Hstore::new()
        .with("key", "value")
        .with("alongkey", "anything");
    let change = hstore.change().set(HstoreRow::settings, Some(again));
    check(
        "L188",
        &as_hash(&change.attribute(HstoreRow::settings).unwrap_or_default()),
    );
    check_held("L189", &["refute_predicate"], !change.has_changes_to_save());
}

#[tokio::test]
async fn adapters__postgresql__hstore__test_hstore_dirty_from_database_equal() {
    if rails_skipped() {
        return;
    }
    let cx = setup().await;
    let db = cx.db();
    let settings = Hstore::new()
        .with("alongkey", "anything")
        .with("key", "value");
    let hstore = HstoreRow::new()
        .set(HstoreRow::settings, Some(settings.clone()))
        .create()
        .on(db)
        .await
        .unwrap();
    let hstore = HstoreRow::find(hstore.id).on(db).await.unwrap();
    check(
        "L197",
        &as_hash(&hstore.settings.clone().unwrap_or_default()),
    );
    let change = hstore.change().set(HstoreRow::settings, Some(settings));
    check_held("L199", &["refute_predicate"], !change.has_changes_to_save());
}
