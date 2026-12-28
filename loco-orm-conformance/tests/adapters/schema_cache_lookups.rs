//! `connection_adapters/schema_cache_test.rb`, the lookup rows (D2717): primary keys, columns, indexes and data
//! sources of `courses` / a missing table, and `columns_hash?`. Rails' `BoundSchemaReflection` is the pool's
//! [`Db`] cache here (`Db::columns_hash`, `Db::columns_hash_cached`, [`Reflect`]).
use loco_orm::reflect::Reflect;
use loco_orm_conformance::mig::Sym;
use loco_orm_conformance::oracle::{check_err, check_held, Dialect as OracleDialect};
use loco_orm_conformance::prelude::*;

async fn first_pk(db: &Db, table: &str) -> Option<String> {
    let mut cache = SchemaCache::new();
    let keys = cache.primary_keys(db, table).await.unwrap()?;
    keys.into_iter().next()
}

#[tokio::test]
async fn connection_adapters__schema_cache__test_primary_key_for_existent_table() {
    let cx = Cx::new(&[]).await;
    check("L206", &first_pk(cx.db(), "courses").await);
}

#[tokio::test]
async fn connection_adapters__schema_cache__test_primary_key_for_non_existent_table() {
    let cx = Cx::new(&[]).await;
    check("L210", &first_pk(cx.db(), "omgponies").await);
}

#[tokio::test]
async fn connection_adapters__schema_cache__test_columns_for_existent_table() {
    let cx = Cx::new(&[]).await;
    check(
        "L214",
        &cx.db().columns_hash("courses").await.unwrap().len(),
    );
}

#[tokio::test]
async fn connection_adapters__schema_cache__test_columns_for_non_existent_table() {
    let cx = Cx::new(&[]).await;
    check_err("L218", &cx.db().columns_hash("omgponies").await);
}

#[tokio::test]
async fn connection_adapters__schema_cache__test_columns_hash_for_existent_table() {
    let cx = Cx::new(&[]).await;
    check(
        "L224",
        &cx.db().columns_hash("courses").await.unwrap().len(),
    );
}

#[tokio::test]
async fn connection_adapters__schema_cache__test_columns_hash_for_non_existent_table() {
    let cx = Cx::new(&[]).await;
    check_err("L228", &cx.db().columns_hash("omgponies").await);
}

#[tokio::test]
async fn connection_adapters__schema_cache__test_indexes_for_existent_table() {
    let cx = Cx::new(&[]).await;
    check(
        "L234",
        &SchemaCache::new()
            .indexes(cx.db(), "courses")
            .await
            .unwrap()
            .len(),
    );
}

#[tokio::test]
async fn connection_adapters__schema_cache__test_indexes_for_non_existent_table() {
    let cx = Cx::new(&[]).await;
    let names: Vec<String> = SchemaCache::new()
        .indexes(cx.db(), "omgponies")
        .await
        .unwrap()
        .into_iter()
        .map(|i| i.name)
        .collect();
    check("L238", &names);
}

#[tokio::test]
async fn connection_adapters__schema_cache__test_data_source_exist() {
    let cx = Cx::new(&[]).await;
    let mut cache = SchemaCache::new();
    let db = cx.db();
    check(
        "L387",
        &cache.data_source_exists(db, "courses").await.unwrap(),
    );
    check("L388", &cache.data_source_exists(db, "foo").await.unwrap());
}

#[tokio::test]
async fn connection_adapters__schema_cache__test_columns_hash_is_populated_by_columns_hash() {
    let cx = Cx::new(&[]).await;
    check("L402", &cx.db().columns_hash_cached("courses"));
    cx.db().columns_hash("courses").await.unwrap();
    check("L406", &cx.db().columns_hash_cached("courses"));
}

#[tokio::test]
async fn connection_adapters__schema_cache__test_columns_hash_is_not_populated_by_data_source_exists(
) {
    let cx = Cx::new(&[]).await;
    let mut cache = SchemaCache::new();
    check("L410", &cache.cached("courses"));
    let exists = cache.data_source_exists(cx.db(), "courses").await.unwrap();
    // The table must have been asked for, or the cache could not have been filled in any case.
    check("L414", &(exists != Some(true) || cache.cached("courses")));
}

// ---- the dump file (D2723): `SchemaCache::dump_to` / `load`, plain and gzip --------------------------------

use loco_orm::exec::CachedColumn;
use loco_orm::migrate::{CachedIndex, SchemaCache};
use loco_orm::query_assertions::check_queries_count;
use std::path::PathBuf;

/// `Tempfile.new(["schema_cache-", ext])`: a path in a directory of its own, removed with the guard.
struct Temp(PathBuf);

impl Temp {
    fn new(test: &str, name: &str) -> (Self, PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "loco_orm_schema_cache_{}_{test}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        (Self(dir), path)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The columns, data source, key and indexes of `courses`, as a cache answers them.
async fn courses_answers(
    db: &Db,
    cache: &mut SchemaCache,
) -> (
    Vec<CachedColumn>,
    Option<bool>,
    Option<Vec<String>>,
    Vec<CachedIndex>,
) {
    (
        cache.columns(db, "courses").await.unwrap(),
        cache.data_source_exists(db, "courses").await.unwrap(),
        cache.primary_keys(db, "courses").await.unwrap(),
        cache.indexes(db, "courses").await.unwrap(),
    )
}

/// What the Rails tests assert of a loaded cache, inside `assert_no_queries(include_schema: true)`: three
/// columns, three in the hash, the data source, the key and one index of `courses`.
///
/// With `cast_types` the block also asks the type of every column (`fetch_cast_type`), as the first block of the YAML
/// tests does.
async fn assert_answers_without_queries(
    db: &Db,
    cache: &mut SchemaCache,
    key: &str,
    cast_types: bool,
) {
    let ((columns, casts, exists, primary_key, indexes), verdict) =
        check_queries_count(Some(0), true, async {
            let columns = cache.columns(db, "courses").await.unwrap();
            let mut casts = 0_usize;
            if cast_types {
                for c in &columns {
                    let cast = cache.fetch_cast_type(db, "courses", &c.name).await;
                    casts += usize::from(cast.unwrap().is_some());
                }
            }
            (
                columns.into_iter().map(|c| c.name).collect::<Vec<_>>(),
                casts,
                cache.data_source_exists(db, "courses").await.unwrap(),
                cache.primary_keys(db, "courses").await.unwrap(),
                cache.indexes(db, "courses").await.unwrap().len(),
            )
        })
        .on(db)
        .await;
    check(key, &queries_sent(0, &verdict));
    // The block's own assertions; each `assert_equal` is recorded with the `assert` it makes itself.
    let mut at = 0;
    let mut next = |kind: &str, wide: usize| {
        let inner = format!("{key}/{at}:{kind}");
        at += wide;
        inner
    };
    check(&next("assert_equal", 2), &columns.len());
    if cast_types {
        check(&next("assert_equal", 2), &casts);
    }
    // `columns_hash`: the columns by name.
    let by_name: std::collections::BTreeSet<_> = columns.iter().collect();
    check(&next("assert_equal", 2), &by_name.len());
    check(&next("assert", 1), &exists);
    check(
        &next("assert_equal", 2),
        &primary_key.and_then(|k| <[String; 1]>::try_from(k).ok().map(|[k]| k)),
    );
    check(&next("assert_equal", 2), &indexes);
}

/// The number of statements an `assert_*_queries(n)` block sent: `n` when the assertion held.
const fn queries_sent(n: usize, verdict: &Result<(), String>) -> usize {
    if verdict.is_ok() {
        n
    } else {
        n + 1
    }
}

async fn dump_and_load(db: &Db, test: &str, name: &str) -> SchemaCache {
    let (guard, path) = Temp::new(test, name);
    SchemaCache::new().dump_to(db, &path).await.unwrap();
    let loaded = SchemaCache::load(&path).unwrap();
    std::mem::forget(guard);
    loaded
}

#[tokio::test]
async fn connection_adapters__schema_cache__test_yaml_dump_and_load() {
    // Rails' dump holds the type of each column; loco-orm's holds the declared type, which PostgreSQL looks up.
    let cx = Cx::new(&[]).await;
    let mut cache = dump_and_load(cx.db(), "yaml", "schema_cache.yml").await;
    assert_answers_without_queries(cx.db(), &mut cache, "L102", true).await;
}

#[tokio::test]
async fn connection_adapters__schema_cache__test_yaml_dump_and_load_with_gzip() {
    // Rails' dump holds the type of each column; loco-orm's holds the declared type, which PostgreSQL looks up.
    let cx = Cx::new(&[]).await;
    let (_guard, path) = Temp::new("yaml_gz", "schema_cache.yml.gz");
    SchemaCache::new().dump_to(cx.db(), &path).await.unwrap();
    // Rails gunzips and loads the YAML by hand, then loads the file the usual way; both read `load`.
    assert_answers_without_queries(
        cx.db(),
        &mut SchemaCache::load(&path).unwrap(),
        "L141",
        true,
    )
    .await;
    assert_answers_without_queries(
        cx.db(),
        &mut SchemaCache::load(&path).unwrap(),
        "L153",
        false,
    )
    .await;
}

#[tokio::test]
async fn connection_adapters__schema_cache__test_marshal_dump_and_load_via_disk() {
    let cx = Cx::new(&[]).await;
    let mut cache = dump_and_load(cx.db(), "marshal", "schema_cache.dump").await;
    assert_answers_without_queries(cx.db(), &mut cache, "L283", false).await;
}

#[tokio::test]
async fn connection_adapters__schema_cache__test_marshal_dump_and_load_with_gzip() {
    let cx = Cx::new(&[]).await;
    let (_guard, path) = Temp::new("marshal_gz", "schema_cache.dump.gz");
    SchemaCache::new().dump_to(cx.db(), &path).await.unwrap();
    assert_answers_without_queries(
        cx.db(),
        &mut SchemaCache::load(&path).unwrap(),
        "L343",
        false,
    )
    .await;
    assert_answers_without_queries(
        cx.db(),
        &mut SchemaCache::load(&path).unwrap(),
        "L354",
        false,
    )
    .await;
}

#[tokio::test]
async fn connection_adapters__schema_cache__test_cache_path_can_be_in_directory() {
    let cx = Cx::new(&[]).await;
    let (_guard, dir) = Temp::new("directory", "nested");
    let filename = dir.join("schema.json");
    check("L119", &filename.exists());
    let dumped = SchemaCache::new().dump_to(cx.db(), &filename).await;
    check_held("L120", &["assert"], dumped.is_ok());
    check("L121", &filename.exists());
}

#[tokio::test]
async fn connection_adapters__schema_cache__test_clearing() {
    let cx = Cx::new(&[]).await;
    let db = cx.db();
    let mut cache = SchemaCache::new();
    cache.columns(db, "courses").await.unwrap();
    cache.data_source_exists(db, "courses").await.unwrap();
    cache.primary_keys(db, "courses").await.unwrap();
    cache.indexes(db, "courses").await.unwrap();
    cache.clear();
    check("L250", &cache.size());
}

#[tokio::test]
async fn connection_adapters__schema_cache__test_clear_data_source_cache() {
    let cx = Cx::new(&[]).await;
    let db = cx.db();
    let mut cache = SchemaCache::new();
    check(
        "L393",
        &cache
            .data_source_exists(db, "courses")
            .await
            .unwrap()
            .is_some_and(|b| b),
    );
    cache.clear_data_source_cache("courses");
    let (_, verdict) = check_queries_count(Some(1), true, async {
        cache.data_source_exists(db, "courses").await.unwrap()
    })
    .on(db)
    .await;
    check("L396", &queries_sent(1, &verdict));
}

#[tokio::test]
async fn connection_adapters__schema_cache__test_marshal_dump_and_load_with_ignored_tables() {
    let cx = Cx::new(&[]).await;
    let db = cx.db();
    // `ActiveRecord.schema_cache_ignored_tables = ["professors"]`
    check("L296", &SchemaCache::new().ignored_table("professors"));
    let ignoring = || SchemaCache::new().ignoring(&["professors"]);
    check("L298", &ignoring().ignored_table("professors"));
    let (_guard, path) = Temp::new("ignored", "schema_cache.dump");
    ignoring().dump_to(db, &path).await.unwrap();
    let mut cache = SchemaCache::load(&path).unwrap().ignoring(&["professors"]);
    check(
        "L310",
        &cache
            .data_source_exists(db, "courses")
            .await
            .unwrap()
            .is_some_and(|b| b),
    );
    check("L311", &cache.columns(db, "courses").await.unwrap().len());
    check("L312", &cache.columns(db, "courses").await.unwrap().len());
    check(
        "L313",
        &cache
            .data_source_exists(db, "courses")
            .await
            .unwrap()
            .is_some_and(|b| b),
    );
    check(
        "L314",
        &cache
            .primary_keys(db, "courses")
            .await
            .unwrap()
            .and_then(|k| k.into_iter().next()),
    );
    check("L315", &cache.indexes(db, "courses").await.unwrap().len());
    // An ignored table answers as a table that does not exist.
    check(
        "L318",
        &cache.data_source_exists(db, "professors").await.unwrap(),
    );
    let mut loaded = SchemaCache::load(&path).unwrap().ignoring(&["professors"]);
    check_err("L319", &loaded.columns(db, "professors").await);
    check_err("L322", &loaded.columns(db, "professors").await);
    check(
        "L325",
        &loaded.primary_keys(db, "professors").await.unwrap(),
    );
    let none: Vec<String> = loaded
        .indexes(db, "professors")
        .await
        .unwrap()
        .into_iter()
        .map(|i| i.name)
        .collect();
    check("L326", &none);
}

// ---- `cached?` and identical gzip dumps (D2734) ------------------------------------------------------------

/// `Digest::MD5.file(path).hexdigest` stand-in: the bytes of the file (equality is all the test asks).
fn file_bytes(path: &std::path::Path) -> Vec<u8> {
    std::fs::read(path).unwrap()
}

#[tokio::test]
async fn connection_adapters__schema_cache__test_cached() {
    let cx = Cx::new(&[]).await;
    let mut cache = SchemaCache::new();
    // `refute`: Rails records no value for a falsy `cached?`.
    check("L65", &cache.cached("courses").then_some(true));
    cache.columns(cx.db(), "courses").await.unwrap();
    check("L68", &cache.cached("courses"));
    let (_guard, path) = Temp::new("cached", "schema_cache.yml");
    cache.dump_to(cx.db(), &path).await.unwrap();
    // `check_schema_cache_dump_version` needs a connection to load the file: without one nothing is cached.
    let gone = Db::connect("sqlite::memory:").await.unwrap();
    gone.close().await;
    let checked = SchemaCache::load_current(&gone, &path).await.unwrap();
    let cached = checked.is_some_and(|c| c.cached("courses"));
    check("L79", &cached.then_some(true));
    // With the check off (`SchemaCache::load`) the file is loaded.
    let loaded = SchemaCache::load(&path).unwrap();
    check("L83", &loaded.cached("courses"));
    check("L86", &SchemaCache::load(&path).unwrap().cached("courses"));
}

#[tokio::test]
async fn connection_adapters__schema_cache__test_gzip_dumps_identical() {
    let cx = Cx::new(&[]).await;
    let mut cache = SchemaCache::new();
    let (_guard_a, a) = Temp::new("gzip_a", "schema_cache.yml.gz");
    cache.dump_to(cx.db(), &a).await.unwrap();
    // `sleep(1)`: the gzip header carries a timestamp in Rails; the second dump comes a second later.
    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    let (_guard_b, b) = Temp::new("gzip_b", "schema_cache.yml.gz");
    cache.dump_to(cx.db(), &b).await.unwrap();
    loco_orm_conformance::oracle::check_pair_equal("L380", &file_bytes(&a), &file_bytes(&b));
}

// ---- dumps Rails wrote as YAML (D2737) ---------------------------------------------------------------------

fn asset(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/assets")
        .join(name)
}

#[tokio::test]
async fn connection_adapters__schema_cache__test_yaml_loads_5_1_dump() {
    let cx = Cx::new(&[]).await;
    let mut cache = SchemaCache::load(&asset("schema_dump_5_1.yml")).unwrap();
    let db = cx.db();
    let (answers, verdict) = check_queries_count(Some(0), false, async {
        (
            cache.columns(db, "posts").await.unwrap(),
            cache.data_source_exists(db, "posts").await.unwrap(),
            cache
                .primary_keys(db, "posts")
                .await
                .unwrap()
                .and_then(|k| k.into_iter().next()),
        )
    })
    .on(db)
    .await;
    let (columns, exists, key) = answers;
    check("L167", &queries_sent(0, &verdict));
    check("L167/0:assert_equal", &columns.len());
    // `columns_hash`: the columns by name.
    let by_name: std::collections::BTreeSet<_> = columns.iter().map(|c| &c.name).collect();
    check("L167/2:assert_equal", &by_name.len());
    check("L167/4:assert", &exists);
    check("L167/5:assert_equal", &key);
}

#[tokio::test]
async fn connection_adapters__schema_cache__test_yaml_loads_5_1_dump_without_indexes_still_queries_for_indexes(
) {
    let cx = Cx::new(&[]).await;
    let mut cache = SchemaCache::load(&asset("schema_dump_5_1.yml")).unwrap();
    let db = cx.db();
    let (indexes, verdict) = check_queries_count(None, true, async {
        cache.indexes(db, "courses").await.unwrap().len()
    })
    .on(db)
    .await;
    // The dump holds no indexes: the one index of `courses` is read from the database (at least one statement).
    let sent = queries_sent(0, &verdict);
    check("L178", &(sent >= 1).then_some(true));
    check("L178/0:assert_equal", &indexes);
}

#[tokio::test]
async fn connection_adapters__schema_cache__test_yaml_load_8_0_dump_without_cast_type_still_get_the_right_one(
) {
    let cx = Cx::new(&[]).await;
    let mut cache = SchemaCache::load(&asset("schema_dump_8_0.yml")).unwrap();
    let db = cx.db();
    let postgres = db.dialect() == loco_orm::Dialect::Postgres;
    let (answers, verdict) =
        check_queries_count(if postgres { None } else { Some(0) }, true, async {
            let columns = cache.columns(db, "courses").await.unwrap();
            let cast = cache.fetch_cast_type(db, "courses", "name").await.unwrap();
            (columns.len(), cast)
        })
        .on(db)
        .await;
    let (columns, cast) = answers;
    // SQLite sends nothing; PostgreSQL resolves the declared type through the catalog: at least one statement,
    // as `assert_queries_count` without a number asks, so the trace holds no count.
    if postgres {
        check_held("L187", &["assert_queries_count"], verdict.is_ok());
    } else {
        check("L195", &queries_sent(0, &verdict));
    }
    // The block's own assertions: the columns, that `name` has a cast type, and which.
    let block = if postgres { "L187" } else { "L195" };
    check(&format!("{block}/0:assert_equal"), &columns);
    let held = ["refute_nil"];
    check_held(&format!("{block}/2:refute_nil"), &held, cast.is_some());
    check(
        &format!("{block}/5:assert_equal"),
        &cast.map(|c| Sym::new(&c)),
    );
}

/// `Marshal.load(Marshal.dump(cache))`: a populated cache written out and read back answers `courses` with no statement
/// sent. `dump_to` fills a cache of its own from the database.
#[tokio::test]
async fn connection_adapters__schema_cache__test_marshal_dump_and_load() {
    let cx = Cx::new(&[]).await;
    let mut cache = SchemaCache::new();
    cache.add(cx.db(), "courses").await.unwrap();
    let (_guard, path) = Temp::new("marshal", "schema_cache.dump");
    cache.write_to(&path).unwrap();
    let mut loaded = SchemaCache::load(&path).unwrap();
    assert_answers_without_queries(cx.db(), &mut loaded, "L263", false).await;
}

/// `#encode_with sorts members`: a cache of the tables `z`, `y`, `x` writes them in order, with a version.
#[tokio::test]
async fn connection_adapters__schema_cache__test_encode_with_sorts_members() {
    let _cx = Cx::new(&[]).await;
    let (_guard, path) = Temp::new("encode_with", "schema_cache.json");
    let values = r#"{"z": [], "y": [], "x": []}"#;
    let coder = format!(
        r#"{{"version": 1, "columns": {values}, "primary_keys": {values}, "data_sources": {}, "indexes": {values}}}"#,
        r#"{"z": true, "y": true, "x": true}"#,
    );
    std::fs::write(&path, coder).unwrap();
    SchemaCache::load(&path).unwrap().write_to(&path).unwrap();
    let dump: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    // The members of a section, their values as the test's nil; `None` when they are not sorted.
    let members = |section: &str| {
        let keys: Vec<&String> = dump[section].as_object().unwrap().keys().collect();
        keys.is_sorted().then(|| {
            keys.into_iter()
                .map(|k| (k.clone(), serde_json::Value::Null))
                .collect::<serde_json::Map<_, _>>()
        })
    };
    for (key, section) in [
        ("L482", "columns"),
        ("L483", "primary_keys"),
        ("L484", "data_sources"),
        ("L485", "indexes"),
    ] {
        check(key, &members(section).map(serde_json::Value::Object));
    }
    check("L486", &dump.get("version").is_some());
}

#[tokio::test]
async fn connection_adapters__schema_cache__test_when_lazily_load_schema_cache_is_set_cache_is_lazily_populated_when_est_connection(
) {
    // Rails: `unless in_memory_db?`; Rails' SQLite run uses a database file, so this one does too.
    if loco_orm_conformance::oracle::rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let (_guard, path) = Temp::new("lazy", "schema_cache.yml");
    std::fs::write(&path, "").unwrap();
    let url = match loco_orm_conformance::oracle::Dialect::current() {
        loco_orm_conformance::oracle::Dialect::Postgres => std::env::var("ORM_PG_URL").unwrap(),
        loco_orm_conformance::oracle::Dialect::Sqlite => {
            format!(
                "sqlite://{}?mode=rwc",
                path.with_file_name("lazy.db").display()
            )
        }
    };
    let connect = |lazy: bool| {
        let options = loco_orm::ConnectOptions::new(&url)
            .schema_cache_path(&path)
            .lazily_load_schema_cache(lazy);
        async move { Db::connect_with(options).await.unwrap() }
    };
    let db = connect(false).await;
    // The cache starts empty.
    check("L426", &db.schema_cache_loaded().then_some(true));
    // Reading it loads it.
    check("L429", &db.schema_cache_version().await.unwrap());
    check("L431", &path.exists());
    check_held_loaded("L432", db.schema_cache_loaded());
    // A new connection starts empty again.
    let db = connect(false).await;
    check("L438", &path.exists());
    check("L439", &db.schema_cache_loaded().then_some(true));
    // With lazy loading on, making the connection loads it.
    let db = connect(true).await;
    db.acquire().await.unwrap().verify().await.unwrap();
    check("L447", &path.exists());
    check_held_loaded("L448", db.schema_cache_loaded());
    let _ = &cx;
}

fn check_held_loaded(key: &str, loaded: bool) {
    loco_orm_conformance::oracle::check_held(key, &["refute_nil"], loaded);
}
