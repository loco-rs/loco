//! The schema cache's file: used when it is of the schema the database has.
use std::path::PathBuf;

use loco_orm::migrate::SchemaCache;
use loco_orm::prelude::*;
use loco_orm::{ConnectOptions, Dialect, NewRow};

use super::run;
use super::support::{statements, targets, File};

#[model(table_name = "parcels")]
pub struct Parcel {
    pub id: Id<Parcel>,
    pub code: String,
    #[column(default)]
    pub size: i32,
}

/// A database at version 5 with `parcels`, and the dump of what a pool read of it.
async fn dumped(options: &ConnectOptions) -> (Db, String) {
    let db = Db::connect_with(options.clone()).await.unwrap();
    let key = if db.dialect() == Dialect::Postgres {
        "bigserial PRIMARY KEY"
    } else {
        "INTEGER PRIMARY KEY"
    };
    for sql in [
        &format!(
            "CREATE TABLE parcels (id {key}, code text NOT NULL, size integer NOT NULL DEFAULT 3)"
        ),
        "CREATE TABLE schema_migrations (version varchar(255) PRIMARY KEY)",
        "INSERT INTO schema_migrations VALUES ('3'), ('5')",
    ] {
        run(&db, sql).await;
    }
    db.columns_hash("parcels").await.unwrap();
    assert_eq!(default_size(&db).await, 3);
    let dump = db.dump_schema_cache().await.unwrap();
    (db, dump)
}

/// The size of a new parcel: the default the pool has read.
async fn default_size<E: Executor>(db: &E) -> i32 {
    let new = Parcel::new().set(Parcel::code, "x").unsaved(db).await;
    new.unwrap().get(Parcel::size).unwrap()
}

/// The next migration: another default and another column.
async fn migrate(db: &Db) {
    for sql in [
        "INSERT INTO schema_migrations VALUES ('8')",
        "ALTER TABLE parcels ADD COLUMN lid text",
    ] {
        run(db, sql).await;
    }
    let sql = if db.dialect() == Dialect::Postgres {
        "ALTER TABLE parcels ALTER COLUMN size SET DEFAULT 4"
    } else {
        "ALTER TABLE parcels RENAME COLUMN size TO old_size"
    };
    run(db, sql).await;
    if db.dialect() == Dialect::Sqlite {
        let sql = "ALTER TABLE parcels ADD COLUMN size integer NOT NULL DEFAULT 4";
        run(db, sql).await;
    }
}

/// The databases under test, each read by more than one pool: SQLite's is a file in `dir`.
async fn databases(dir: &Dir, name: &str) -> Vec<ConnectOptions> {
    let mut all = targets(name).await;
    all[0] = ConnectOptions::new(format!("sqlite://{}/a.db?mode=rwc", dir.0.display()));
    all
}

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("own_cached_{name}_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A dump of another schema version is left alone, whichever way it is loaded.
#[tokio::test]
async fn a_dump_of_another_version_is_ignored() {
    let dir = Dir::new("version");
    let path = dir.0.join("schema_cache.json");
    for options in databases(&dir, "own_ca_version").await {
        let (db, dump) = dumped(&options).await;
        std::fs::write(&path, &dump).unwrap();
        let named = options.clone().schema_cache_path(&path);
        let unchecked = named.clone().check_schema_cache_dump_version(false);

        // Of this version: used, and the table is not read.
        run(&db, "ALTER TABLE parcels ADD COLUMN unseen text").await;
        let warm = Db::connect_with(named.clone()).await.unwrap();
        assert!(!warm.schema_cache_loaded());
        assert_eq!(
            warm.column_names("parcels").await.unwrap(),
            ["id", "code", "size"]
        );
        assert!(warm.schema_cache_loaded());
        warm.close().await;
        let warm = Db::connect_with(options.clone()).await.unwrap();
        assert!(warm.load_schema_cache(&dump).await.unwrap());
        assert_eq!(warm.column_names("parcels").await.unwrap().len(), 3);
        warm.close().await;

        migrate(&db).await;
        let late = Db::connect_with(options.clone()).await.unwrap();
        assert!(!late.load_schema_cache(&dump).await.unwrap());
        assert_eq!(late.schema_cache_size(), 0);
        late.close().await;
        for lazy in [false, true] {
            let late = named.clone().lazily_load_schema_cache(lazy);
            let late = Db::connect_with(late).await.unwrap();
            late.acquire().await.unwrap().verify().await.unwrap();
            assert_eq!(late.schema_cache_loaded(), lazy);
            if lazy {
                assert_eq!(late.schema_cache_size(), 0);
            }
            assert_eq!(default_size(&late).await, 4);
            let names = late.column_names("parcels").await.unwrap();
            assert!(names.contains(&"lid".to_owned()), "{names:?}");
            assert_eq!(late.schema_cache_version().await.unwrap(), 8);
            late.close().await;
        }

        // Unchecked: used as it is.
        let old = Db::connect_with(unchecked.clone()).await.unwrap();
        assert_eq!(default_size(&old).await, 3);
        assert_eq!(old.column_names("parcels").await.unwrap().len(), 3);
        // What changes afterwards is read again.
        old.clear_schema_cache();
        assert!(old.column_names("parcels").await.unwrap().len() > 3);
        old.close().await;
        let old = Db::connect_with(unchecked).await.unwrap();
        old.reset_column_information("parcels");
        assert!(old.column_names("parcels").await.unwrap().len() > 3);
        assert!(old.load_schema_cache(&dump).await.unwrap());
        old.close().await;
        db.close().await;
    }
}

/// A dump without a version is taken as current; a file that is no dump is left alone.
#[tokio::test]
async fn a_dump_without_a_version_is_used() {
    let dir = Dir::new("bare");
    let path = dir.0.join("schema_cache.json");
    for options in databases(&dir, "own_ca_bare").await {
        let (db, dump) = dumped(&options).await;
        let mut bare: serde_json::Value = serde_json::from_str(&dump).unwrap();
        assert_eq!(bare["version"], 5);
        bare.as_object_mut().unwrap().remove("version");
        run(&db, "ALTER TABLE parcels ADD COLUMN unseen text").await;
        for (text, columns) in [
            (bare.to_string(), 3),
            ("no dump".into(), 4),
            (" ".into(), 4),
        ] {
            std::fs::write(&path, text).unwrap();
            let warm = options.clone().schema_cache_path(&path);
            let warm = Db::connect_with(warm).await.unwrap();
            assert_eq!(warm.column_names("parcels").await.unwrap().len(), columns);
            warm.close().await;
        }
        assert!(db.load_schema_cache("no dump").await.is_err());
        db.close().await;
    }
}

/// One connection is enough to compare, inside a transaction too, and the versions are read once.
#[tokio::test]
async fn the_version_is_compared_once_on_the_callers_connection() {
    let dir = Dir::new("once");
    let path = dir.0.join("schema_cache.json");
    for options in databases(&dir, "own_ca_once").await {
        let (db, dump) = dumped(&options).await;
        std::fs::write(&path, &dump).unwrap();
        let warm = options.clone().schema_cache_path(&path).max_connections(1);
        let warm = Db::connect_with(warm).await.unwrap();
        let log = statements(&warm);
        let tx = warm.begin().await.unwrap();
        assert_eq!(default_size(&tx).await, 3);
        tx.rollback().await.unwrap();
        // The comparison is the framework's own read, not reported to a subscriber.
        let sent = log.all();
        assert!(
            sent.len() == 2 && sent[0].starts_with("BEGIN") && sent[1] == "ROLLBACK",
            "{sent:?}"
        );
        // Compared when it was loaded, not at each use.
        migrate(&db).await;
        assert_eq!(warm.column_names("parcels").await.unwrap().len(), 3);
        warm.close().await;
        db.close().await;
    }
}

/// The YAML dump carries the schema version too.
#[tokio::test]
async fn a_schema_cache_object_knows_its_version() {
    let dir = Dir::new("object");
    for options in databases(&dir, "own_ca_object").await {
        let (db, _) = dumped(&options).await;
        for file in ["schema_cache.yml", "schema_cache.yml.gz"] {
            let path = dir.0.join(file);
            let mut cache = SchemaCache::new();
            assert_eq!(cache.version(), None);
            cache.dump_to(&db, &path).await.unwrap();
            assert_eq!(cache.version(), Some(5));
            assert_eq!(SchemaCache::load(&path).unwrap().version(), Some(5));
            let current = SchemaCache::load_current(&db, &path).await.unwrap();
            assert!(current.unwrap().cached("parcels"));
        }
        let path = dir.0.join("tasks.yml");
        loco_orm::migrate::DatabaseTasks::new(&dir.0)
            .dump_schema_cache(&db, &path)
            .await
            .unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("---\nversion: 5\n"), "{text}");
        migrate(&db).await;
        let path = dir.0.join("schema_cache.yml");
        assert!(SchemaCache::load_current(&db, &path)
            .await
            .unwrap()
            .is_none());
        assert!(SchemaCache::load(&path).unwrap().cached("parcels"));
        db.close().await;
    }
}

/// The dump holds the type symbol of each column, so reading it from the dump asks the database nothing. One
/// written without them still answers.
#[tokio::test]
async fn a_dumped_column_knows_its_type() {
    for options in targets("own_mg_cast").await {
        let (db, dump) = dumped(&options).await;
        let dir = File::new("cast");
        let path = dir.0.join("cache.json");
        SchemaCache::new().dump_to(&db, &path).await.unwrap();
        let sent = statements(&db);
        let mut cache = SchemaCache::load(&path).unwrap();
        for (column, wanted) in [("code", "text"), ("size", "integer")] {
            let found = cache.fetch_cast_type(&db, "parcels", column).await.unwrap();
            assert_eq!(found.as_deref(), Some(wanted));
        }
        assert!(sent.all().is_empty(), "{:?}", sent.all());
        assert!(dump.contains("\"cast_type\":\"integer\""), "{dump}");

        let mut old: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        for column in old["columns"]["parcels"].as_array_mut().unwrap() {
            column.as_object_mut().unwrap().remove("cast_type").unwrap();
        }
        std::fs::write(&path, old.to_string()).unwrap();
        let mut cache = SchemaCache::load(&path).unwrap();
        let found = cache.fetch_cast_type(&db, "parcels", "size").await.unwrap();
        assert_eq!(found.as_deref(), Some("integer"));
    }
}

/// Another dump on an open pool: what the pool held is gone, and the file is read when a table is next needed.
#[tokio::test]
async fn an_open_pool_takes_another_schema_cache_file() {
    let dir = Dir::new("other");
    let path = dir.0.join("schema_cache.json");
    for options in databases(&dir, "own_ca_other").await {
        let (db, dump) = dumped(&options).await;
        // A dump that says something the database does not, so that its use can be seen.
        let mut given: serde_json::Value = serde_json::from_str(&dump).unwrap();
        let columns = given["columns"]["parcels"].as_array_mut().unwrap();
        columns.pop();
        let fewer = columns.len();
        std::fs::write(&path, given.to_string()).unwrap();

        let pool = Db::connect_with(options.clone()).await.unwrap();
        assert_eq!(pool.column_names("parcels").await.unwrap().len(), fewer + 1);
        pool.set_schema_cache_path(&path);
        assert!(!pool.columns_hash_cached("parcels"));
        assert_eq!(pool.column_names("parcels").await.unwrap().len(), fewer);
        // No such file: the pool reads the database.
        pool.set_schema_cache_path(dir.0.join("does-not-exist"));
        assert!(!pool.columns_hash_cached("parcels"));
        assert_eq!(pool.column_names("parcels").await.unwrap().len(), fewer + 1);
        pool.close().await;
        db.close().await;
    }
}
