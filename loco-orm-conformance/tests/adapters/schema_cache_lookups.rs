//! `connection_adapters/schema_cache_test.rb`, the lookup rows (D2717): primary keys, columns, indexes and data
//! sources of `courses` / a missing table, and `columns_hash?`. Rails' `BoundSchemaReflection` is the pool's
//! [`Db`] cache here (`Db::columns_hash`, `Db::columns_hash_cached`, [`Reflect`]).
use loco_orm::reflect::Reflect;
use loco_orm_conformance::oracle::check_err;
use loco_orm_conformance::prelude::*;

async fn first_pk(db: &Db, table: &str) -> Option<String> {
    Reflect::schema(db)
        .primary_key(table)
        .await
        .unwrap()
        .into_iter()
        .next()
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
        &Reflect::schema(cx.db())
            .indexes("courses")
            .await
            .unwrap()
            .len(),
    );
}

#[tokio::test]
async fn connection_adapters__schema_cache__test_indexes_for_non_existent_table() {
    let cx = Cx::new(&[]).await;
    let names: Vec<String> = Reflect::schema(cx.db())
        .indexes("omgponies")
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|i| i.name)
        .collect();
    check("L238", &names);
}

#[tokio::test]
async fn connection_adapters__schema_cache__test_data_source_exist() {
    let cx = Cx::new(&[]).await;
    let schema = Reflect::schema(cx.db());
    check("L387", &schema.data_source_exists("courses").await.unwrap());
    check("L388", &schema.data_source_exists("foo").await.unwrap());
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
    check("L410", &cx.db().columns_hash_cached("courses"));
    Reflect::schema(cx.db())
        .data_source_exists("courses")
        .await
        .unwrap();
    check("L414", &cx.db().columns_hash_cached("courses"));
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
async fn assert_answers_without_queries(db: &Db, cache: &mut SchemaCache, key: &str) {
    let (_answers, verdict) = check_queries_count(db, Some(0), true, async {
        (
            cache.columns(db, "courses").await.unwrap().len(),
            cache.data_source_exists(db, "courses").await.unwrap(),
            cache
                .primary_keys(db, "courses")
                .await
                .unwrap()
                .and_then(|k| k.into_iter().next()),
            cache.indexes(db, "courses").await.unwrap().len(),
        )
    })
    .await;
    check(key, &queries_sent(0, &verdict));
}

/// The number of statements an `assert_*_queries(n)` block sent: `n` when the assertion held.
fn queries_sent(n: usize, verdict: &Result<(), String>) -> usize {
    if verdict.is_ok() {
        n
    } else {
        n + 1
    }
}

async fn dump_and_load(db: &Db, test: &str, name: &str) -> SchemaCache {
    let (_guard, path) = Temp::new(test, name);
    SchemaCache::new().dump_to(db, &path).await.unwrap();
    let loaded = SchemaCache::load(&path).unwrap();
    std::mem::forget(_guard);
    loaded
}

#[tokio::test]
async fn connection_adapters__schema_cache__test_yaml_dump_and_load() {
    let cx = Cx::new(&[]).await;
    let mut cache = dump_and_load(cx.db(), "yaml", "schema_cache.yml").await;
    assert_answers_without_queries(cx.db(), &mut cache, "L102").await;
}

#[tokio::test]
async fn connection_adapters__schema_cache__test_yaml_dump_and_load_with_gzip() {
    let cx = Cx::new(&[]).await;
    let (_guard, path) = Temp::new("yaml_gz", "schema_cache.yml.gz");
    SchemaCache::new().dump_to(cx.db(), &path).await.unwrap();
    // Rails gunzips and loads the YAML by hand, then loads the file the usual way; both read `load`.
    assert_answers_without_queries(cx.db(), &mut SchemaCache::load(&path).unwrap(), "L141").await;
    assert_answers_without_queries(cx.db(), &mut SchemaCache::load(&path).unwrap(), "L153").await;
}

#[tokio::test]
async fn connection_adapters__schema_cache__test_marshal_dump_and_load_via_disk() {
    let cx = Cx::new(&[]).await;
    let mut cache = dump_and_load(cx.db(), "marshal", "schema_cache.dump").await;
    assert_answers_without_queries(cx.db(), &mut cache, "L283").await;
}

#[tokio::test]
async fn connection_adapters__schema_cache__test_marshal_dump_and_load_with_gzip() {
    let cx = Cx::new(&[]).await;
    let (_guard, path) = Temp::new("marshal_gz", "schema_cache.dump.gz");
    SchemaCache::new().dump_to(cx.db(), &path).await.unwrap();
    assert_answers_without_queries(cx.db(), &mut SchemaCache::load(&path).unwrap(), "L343").await;
    assert_answers_without_queries(cx.db(), &mut SchemaCache::load(&path).unwrap(), "L354").await;
}

#[tokio::test]
async fn connection_adapters__schema_cache__test_cache_path_can_be_in_directory() {
    let cx = Cx::new(&[]).await;
    let (_guard, dir) = Temp::new("directory", "nested");
    let filename = dir.join("schema.json");
    check("L119", &filename.exists());
    SchemaCache::new()
        .dump_to(cx.db(), &filename)
        .await
        .unwrap();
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
    let (_, verdict) = check_queries_count(db, Some(1), true, async {
        cache.data_source_exists(db, "courses").await.unwrap()
    })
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
    // Rails refuses a dump whose version it cannot check without a connection (L79) and loads it once the check is off
    // (L83); `SchemaCache::load` reads the file as it is.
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
    let (answers, verdict) = check_queries_count(db, Some(0), false, async {
        (
            cache.columns(db, "posts").await.unwrap().len(),
            cache.data_source_exists(db, "posts").await.unwrap(),
            cache
                .primary_keys(db, "posts")
                .await
                .unwrap()
                .and_then(|k| k.into_iter().next()),
        )
    })
    .await;
    // The 11 columns, the data source and the key `id` the YAML holds, with no statement sent.
    let held = answers.0 == 11 && answers.1 == Some(true) && answers.2.as_deref() == Some("id");
    check(
        "L167",
        &if held {
            queries_sent(0, &verdict)
        } else {
            usize::MAX
        },
    );
}

#[tokio::test]
async fn connection_adapters__schema_cache__test_yaml_loads_5_1_dump_without_indexes_still_queries_for_indexes(
) {
    let cx = Cx::new(&[]).await;
    let mut cache = SchemaCache::load(&asset("schema_dump_5_1.yml")).unwrap();
    let db = cx.db();
    let (indexes, verdict) = check_queries_count(db, None, true, async {
        cache.indexes(db, "courses").await.unwrap().len()
    })
    .await;
    // The dump holds no indexes: the one index of `courses` is read from the database (at least one statement).
    let sent = queries_sent(0, &verdict);
    check("L178", &(indexes == 1 && sent >= 1).then_some(true));
}

#[tokio::test]
async fn connection_adapters__schema_cache__test_yaml_load_8_0_dump_without_cast_type_still_get_the_right_one(
) {
    let cx = Cx::new(&[]).await;
    let mut cache = SchemaCache::load(&asset("schema_dump_8_0.yml")).unwrap();
    let db = cx.db();
    let postgres = db.dialect() == loco_orm::Dialect::Postgres;
    let (answers, verdict) =
        check_queries_count(db, if postgres { None } else { Some(0) }, true, async {
            let columns = cache.columns(db, "courses").await.unwrap();
            let cast = cache.fetch_cast_type(db, "courses", "name").await.unwrap();
            (columns.len(), cast)
        })
        .await;
    let held = answers.0 == 3 && answers.1.as_deref() == Some("string");
    // SQLite sends nothing; PostgreSQL resolves the declared type through the catalog (at least one statement).
    let key = if postgres { "L187" } else { "L195" };
    loco_orm_conformance::oracle::check_held(
        key,
        &["assert_no_queries", "assert_queries_count"],
        held && verdict.is_ok(),
    );
}

/// `Marshal.load(Marshal.dump(cache))`: a populated cache copied by value (the in-memory counterpart of the dump
/// files above) answers `courses` with no statement sent.
#[tokio::test]
async fn connection_adapters__schema_cache__test_marshal_dump_and_load() {
    let cx = Cx::new(&[]).await;
    let mut cache = SchemaCache::new();
    cache.add(cx.db(), "courses").await.unwrap();
    let mut copy = cache.clone();
    assert_answers_without_queries(cx.db(), &mut copy, "L263").await;
}

/// `#encode_with sorts members`: the dump lists the tables of every section in order, and carries a version.
#[tokio::test]
async fn connection_adapters__schema_cache__test_encode_with_sorts_members() {
    let cx = Cx::new(&[]).await;
    let (_guard, path) = Temp::new("encode_with", "schema_cache.json");
    SchemaCache::new().dump_to(cx.db(), &path).await.unwrap();
    let dump: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let sorted = |section: &str| {
        let keys: Vec<&String> = dump[section].as_object().unwrap().keys().collect();
        !keys.is_empty() && keys.windows(2).all(|pair| pair[0] <= pair[1])
    };
    loco_orm_conformance::oracle::check_passes("L482", sorted("columns"));
    loco_orm_conformance::oracle::check_passes("L483", sorted("primary_keys"));
    loco_orm_conformance::oracle::check_passes("L484", sorted("data_sources"));
    loco_orm_conformance::oracle::check_passes("L485", sorted("indexes"));
    loco_orm_conformance::oracle::check_passes("L486", dump.get("version").is_some());
}

/// `schema_cache_path:` in the configuration: the cache is read from its dump on first use, or when the pool
/// connects with `lazily_load_schema_cache`. (Rails runs this on a file database; so does this: an in-memory one
/// is a different database per connection.)
#[tokio::test]
async fn connection_adapters__schema_cache__test_when_lazily_load_schema_cache_is_set_cache_is_lazily_populated_when_est_connection(
) {
    use loco_orm::ConnectOptions;
    use loco_orm_conformance::oracle::check_passes;
    let _cx = Cx::new(&[]).await;
    let (_guard, db_path) = Temp::new("lazily", "db.sqlite3");
    let cache_path = db_path.with_file_name("schema_cache.json");
    // `Tempfile.new(["schema_cache-", ".yml"])`: an empty file that exists
    std::fs::write(&cache_path, "").unwrap();
    let url = format!("sqlite://{}?mode=rwc", db_path.display());
    let options = || ConnectOptions::new(url.clone()).schema_cache_path(&cache_path);

    let db = Db::connect_with(options()).await.unwrap();
    loco_orm::raw::execute("CREATE TABLE schema_migrations (version varchar(255) PRIMARY KEY)")
        .run(&db)
        .await
        .unwrap();
    loco_orm::raw::execute("INSERT INTO schema_migrations (version) VALUES ('20200101000000')")
        .run(&db)
        .await
        .unwrap();

    // cache starts empty
    check_passes("L426", !db.schema_cache_loaded());
    // now we access the cache, causing it to load
    check_passes("L429", db.schema_cache_version().await.unwrap().is_some());
    check_passes("L431", cache_path.exists());
    check_passes("L432", db.schema_cache_loaded());

    // the cache is empty again on a new connection
    let db = Db::connect_with(options()).await.unwrap();
    check_passes("L438", cache_path.exists());
    check_passes("L439", !db.schema_cache_loaded());

    // loaded upon connection when lazily loading is on
    let db = Db::connect_with(options().lazily_load_schema_cache(true))
        .await
        .unwrap();
    let _connection = db.acquire().await.unwrap();
    check_passes("L447", cache_path.exists());
    check_passes("L448", db.schema_cache_loaded());
}
