//! `db::dump` writes the file that `db::seed` loads back.

use loco_orm::{encryption::Encryptor, prelude::*, raw, Dialect, Encrypted, Writable};
use loco_rs::db;

use super::{on_each_dialect, Deserialize, FsPath, TestDb};

/// As `cargo loco generate authentication` writes it.
#[model(table_name = "dump_users", timestamps)]
#[derive(Deserialize)]
#[has_secure_password(algorithm = argon2id)]
pub struct User {
    pub id: Id<User>,
    #[validate(email, uniqueness)]
    pub email: String,
}

#[db_enum(text)]
#[derive(Deserialize)]
pub enum State {
    Draft,
    InReview,
}

/// Its names in a file are not those in the database.
#[db_enum(int)]
#[derive(Deserialize)]
#[serde(rename_all = "SCREAMING-KEBAB-CASE")]
pub enum Level {
    VeryLow = 10,
    High = 20,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, Deserialize)]
pub struct Address {
    street: String,
    floors: Vec<i32>,
}

pub struct Keys;
impl loco_orm::encryption::Scheme for Keys {
    fn encryptor() -> &'static Encryptor {
        static KEYS: std::sync::OnceLock<Encryptor> = std::sync::OnceLock::new();
        KEYS.get_or_init(|| {
            let config = serde_json::json!({
                "primary_key": "p", "deterministic_key": "d", "key_derivation_salt": "s",
            });
            Encryptor::new(&serde_json::from_value(config).unwrap()).unwrap()
        })
    }
}

#[model(table_name = "dump_things", default_scope = visible)]
#[derive(Deserialize)]
pub struct Thing {
    pub id: Id<Thing>,
    pub title: String,
    pub note: Option<String>,
    pub done: bool,
    pub small: i32,
    pub ratio: f64,
    pub price: Decimal,
    pub day: Option<Date>,
    pub at: Option<Time>,
    pub moment: Timestamp,
    pub local: Option<NaiveDateTime>,
    pub token: Uuid,
    pub state: State,
    pub level: Option<Level>,
    pub extra: Json<serde_json::Value>,
    pub address: Option<Json<Address>>,
    pub picture: Option<Vec<u8>>,
    pub secret: Option<Encrypted<Keys>>,
    #[soft_delete]
    pub deleted_at: Option<Timestamp>,
}

fn visible(query: Query<Thing>) -> Query<Thing> {
    query.filter(Thing::done.eq(true))
}

#[db_enum(text)]
#[derive(Deserialize)]
pub enum Kind {
    Dog,
    Cat,
}

#[model(table_name = "dump_animals", sti(column = kind))]
#[derive(Deserialize)]
pub struct Animal {
    pub id: Id<Animal>,
    pub kind: Option<Kind>,
    pub name: String,
}

#[model(table_name = "dump_animals", sti(column = kind, kinds = [Kind::Dog], within = [Animal]))]
#[derive(Deserialize)]
pub struct Dog {
    pub id: Id<Dog>,
    pub kind: Kind,
    pub name: String,
}

/// A key that is not a number.
#[model(table_name = "dump_tags")]
#[derive(Deserialize)]
pub struct Tag {
    pub id: Id<Tag, Uuid>,
    pub name: String,
}

#[model(table_name = "dump_countries")]
#[derive(Deserialize)]
pub struct Country {
    #[primary_key]
    pub code: String,
    pub name: String,
}

/// A join table with a key of two columns.
#[model(table_name = "dump_product_tags", primary_key = (product_id, tag_id))]
#[derive(Deserialize)]
pub struct ProductTag {
    pub product_id: i64,
    pub tag_id: i64,
    pub note: Option<String>,
}

#[model(table_name = "dump_readings", primary_key = none)]
#[derive(Deserialize)]
pub struct Reading {
    pub sensor: String,
    pub value: Option<i64>,
}

/// `Tag` with a field its file would lack.
#[model(table_name = "dump_tags")]
#[derive(Deserialize)]
pub struct Forgetful {
    pub id: Id<Forgetful, Uuid>,
    #[serde(skip)]
    pub name: String,
}

/// `Tag` with a field that refuses every value, and quotes it.
#[model(table_name = "dump_tags")]
#[derive(Deserialize)]
pub struct Refusing {
    pub id: Id<Refusing, Uuid>,
    #[serde(deserialize_with = "refuse")]
    pub name: String,
}

fn refuse<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    let name = String::deserialize(deserializer)?;
    Err(serde::de::Error::custom(format!("`{name}` is refused")))
}

/// `Tag` whose file has another name for a column.
#[model(table_name = "dump_tags")]
#[derive(Deserialize)]
pub struct Renamed {
    pub id: Id<Renamed, Uuid>,
    #[serde(rename = "label")]
    pub name: String,
}

/// `Animal` without one of the table's columns.
#[model(table_name = "dump_animals")]
#[derive(Deserialize)]
pub struct Nameless {
    pub id: Id<Nameless>,
    pub kind: Option<Kind>,
}

#[model(table_name = "dump_animals", ignored_columns = ["name"])]
#[derive(Deserialize)]
pub struct Ignoring {
    pub id: Id<Ignoring>,
    pub kind: Option<Kind>,
}

const SQLITE: [&str; 7] = [
    "CREATE TABLE dump_users (id INTEGER PRIMARY KEY AUTOINCREMENT, email TEXT NOT NULL, password_digest TEXT, \
     created_at TEXT NOT NULL, updated_at TEXT NOT NULL)",
    "CREATE TABLE dump_things (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL, note TEXT, done BOOLEAN NOT NULL, \
     small INTEGER NOT NULL, ratio REAL NOT NULL, price DECIMAL(20,6) NOT NULL, day DATE, at TIME, moment DATETIME NOT NULL, \
     local DATETIME, token UUID NOT NULL, state TEXT NOT NULL, level INTEGER, extra JSON NOT NULL, address JSON, \
     picture BLOB, secret TEXT, deleted_at DATETIME)",
    "CREATE TABLE dump_animals (id INTEGER PRIMARY KEY AUTOINCREMENT, kind TEXT, name TEXT NOT NULL)",
    "CREATE TABLE dump_tags (id UUID PRIMARY KEY NOT NULL, name TEXT NOT NULL)",
    "CREATE TABLE dump_countries (code TEXT PRIMARY KEY NOT NULL, name TEXT NOT NULL)",
    "CREATE TABLE dump_product_tags (product_id BIGINT NOT NULL, tag_id BIGINT NOT NULL, note TEXT, \
     PRIMARY KEY (product_id, tag_id))",
    "CREATE TABLE dump_readings (sensor TEXT NOT NULL, value BIGINT)",
];

const POSTGRES: [&str; 7] = [
    "CREATE TABLE dump_users (id BIGINT GENERATED BY DEFAULT AS IDENTITY PRIMARY KEY, email TEXT NOT NULL, \
     password_digest TEXT, created_at TIMESTAMPTZ NOT NULL, updated_at TIMESTAMPTZ NOT NULL)",
    "CREATE TABLE dump_things (id BIGSERIAL PRIMARY KEY, title TEXT NOT NULL, note TEXT, done BOOLEAN NOT NULL, \
     small INTEGER NOT NULL, ratio DOUBLE PRECISION NOT NULL, price NUMERIC(20,6) NOT NULL, day DATE, at TIME, \
     moment TIMESTAMPTZ NOT NULL, local TIMESTAMP, token UUID NOT NULL, state TEXT NOT NULL, level INTEGER, \
     extra JSONB NOT NULL, address JSONB, picture BYTEA, secret TEXT, deleted_at TIMESTAMPTZ)",
    "CREATE TABLE dump_animals (id BIGSERIAL PRIMARY KEY, kind TEXT, name TEXT NOT NULL)",
    "CREATE TABLE dump_tags (id UUID PRIMARY KEY, name TEXT NOT NULL)",
    "CREATE TABLE dump_countries (code TEXT PRIMARY KEY NOT NULL, name TEXT NOT NULL)",
    "CREATE TABLE dump_product_tags (product_id BIGINT NOT NULL, tag_id BIGINT NOT NULL, note TEXT, \
     PRIMARY KEY (product_id, tag_id))",
    "CREATE TABLE dump_readings (sensor TEXT NOT NULL, value BIGINT)",
];

async fn run(db: &Db, sql: &str) {
    raw::execute(sql).run().on(db).await.unwrap();
}

async fn opened(test_db: &TestDb) -> Db {
    let clock = loco_rs::clock::Clock::system();
    let db = db::connect(&test_db.config().database, &clock)
        .await
        .unwrap();
    let tables = if db.dialect() == Dialect::Sqlite {
        SQLITE
    } else {
        POSTGRES
    };
    for sql in tables {
        run(&db, sql).await;
    }
    db
}

/// Dumps `M`, empties its table, seeds it from the file and dumps it again: the file, both times the same.
async fn round_trip<M>(db: &Db, folder: &FsPath) -> String
where
    M: Writable + serde::de::DeserializeOwned + loco_orm::write::NewRow<M>,
    Db: loco_orm::Writes<M>,
    loco_orm::Current: loco_orm::Writes<M>,
{
    let path = folder.join("deep/rows.yaml");
    db::dump::<M>(db, &path).await.unwrap();
    let first = std::fs::read_to_string(&path).unwrap();
    run(db, &format!("DELETE FROM {}", M::TABLE)).await;
    db::seed::<M>(db, &path).await.unwrap();
    db::dump::<M>(db, &path).await.unwrap();
    // Each write of an encrypted value has a ciphertext of its own.
    let clear = |text: &str| -> Vec<String> {
        let lines = text.lines().filter(|line| !line.contains("secret:"));
        lines.map(ToOwned::to_owned).collect()
    };
    assert_eq!(
        clear(&first),
        clear(&std::fs::read_to_string(&path).unwrap())
    );
    // Nothing is left beside it.
    let files = std::fs::read_dir(path.parent().unwrap()).unwrap().count();
    assert_eq!(files, 1);
    first
}

fn things() -> [loco_orm::write::Build<Thing>; 2] {
    let moment: Timestamp = "2025-03-01T10:11:12.123456Z".parse().unwrap();
    let full = Thing::new()
        .set(Thing::title, "yes: \"quoted\"\n- and long\n")
        .set(Thing::note, "2024-01-01")
        .set(Thing::done, true)
        .set(Thing::small, -7)
        .set(Thing::ratio, 0.1)
        .set(Thing::price, "123456789.012345".parse::<Decimal>().unwrap())
        .set(Thing::day, "2024-02-29".parse::<Date>().ok())
        .set(Thing::at, "23:59:58.5".parse::<Time>().ok())
        .set(Thing::moment, moment)
        .set(Thing::local, Some(moment.naive_utc()))
        .set(Thing::token, Uuid::from_u128(7))
        .set(Thing::state, State::InReview)
        .set(Thing::level, Some(Level::High))
        .set(
            Thing::extra,
            Json(serde_json::json!({"a": [1, null, "x"], "b": 1.5})),
        )
        .set(
            Thing::address,
            Some(Json(Address {
                street: "Main".into(),
                floors: vec![1, 2],
            })),
        )
        .set(Thing::picture, Some(vec![0, 255, 10]))
        .set(Thing::secret, Some(Encrypted::new("hidden")))
        .set(Thing::deleted_at, Some(moment));
    let empty = Thing::new()
        .set(Thing::title, "")
        .set(Thing::done, false)
        .set(Thing::small, 0)
        .set(Thing::ratio, 3.0)
        .set(Thing::price, Decimal::ZERO)
        .set(Thing::moment, moment)
        .set(Thing::token, Uuid::nil())
        .set(Thing::state, State::Draft)
        .set(Thing::extra, Json(serde_json::Value::Null));
    [full, empty]
}

#[tokio::test]
async fn every_kind_of_value_comes_back() {
    on_each_dialect(|test_db| async move {
        let db = opened(&test_db).await;
        let folder = tree_fs::TreeBuilder::default().drop(true).create().unwrap();
        for thing in things() {
            thing.create().on(&db).await.unwrap();
        }
        let before = Thing::unscoped().with_deleted().order(Thing::id).all();
        let before = before.on(&db).await.unwrap();
        assert_eq!(before.len(), 2);
        let text = round_trip::<Thing>(&db, &folder.root).await;
        assert!(!text.contains("hidden"), "{text}");
        assert!(
            text.contains("HIGH") && text.contains("in_review"),
            "{text}"
        );
        let after = Thing::unscoped().with_deleted().order(Thing::id).all();
        for (was, is) in before.iter().zip(after.on(&db).await.unwrap()) {
            // `Debug` does not show an encrypted value.
            assert_eq!(format!("{was:?}"), format!("{is:?}"));
            assert!(was.secret == is.secret);
        }
        db.close().await;
        test_db.drop_db().await;
    })
    .await;
}

/// The digest is in the file, so the user signs in afterwards, and the next key is free.
#[tokio::test]
async fn a_generated_user_comes_back_with_the_password() {
    on_each_dialect(|test_db| async move {
        let db = opened(&test_db).await;
        let folder = tree_fs::TreeBuilder::default().drop(true).create().unwrap();
        for email in ["ada@example.com", "bob@example.com"] {
            let user = User::new().set(User::email, email);
            let user = user.set(User::password, "12341234").create().on(&db).await;
            user.unwrap();
        }
        let text = round_trip::<User>(&db, &folder.root).await;
        assert!(text.contains("password_digest: $argon2id$"), "{text}");
        let ada = User::find(1).on(&db).await.unwrap();
        assert!(ada.authenticate("12341234"));
        let next = User::new().set(User::email, "cy@example.com");
        let next = next.set(User::password, "12341234").create().on(&db).await;
        assert_eq!(next.unwrap().id, Id::new(3));
        db.close().await;
        test_db.drop_db().await;
    })
    .await;
}

#[tokio::test]
async fn a_family_is_written_with_its_types() {
    on_each_dialect(|test_db| async move {
        let db = opened(&test_db).await;
        let folder = tree_fs::TreeBuilder::default().drop(true).create().unwrap();
        run(
            &db,
            "INSERT INTO dump_animals (id, kind, name) VALUES (3, NULL, 'any'), (1, 'dog', 'Rex'), (2, 'cat', 'Tom')",
        )
        .await;
        let path = folder.root.join("dogs.yaml");
        db::dump::<Dog>(&db, &path).await.unwrap();
        let dogs = std::fs::read_to_string(&path).unwrap();
        assert_eq!(dogs, "- id: 1\n  kind: dog\n  name: Rex\n");
        let all = round_trip::<Animal>(&db, &folder.root).await;
        assert_eq!(
            all,
            "- id: 1\n  kind: dog\n  name: Rex\n- id: 2\n  kind: cat\n  name: Tom\n\
             - id: 3\n  kind: null\n  name: any\n"
        );
        db.close().await;
        test_db.drop_db().await;
    })
    .await;
}

#[tokio::test]
async fn an_empty_table_and_many_rows_with_uuid_keys_come_back() {
    on_each_dialect(|test_db| async move {
        let db = opened(&test_db).await;
        let folder = tree_fs::TreeBuilder::default().drop(true).create().unwrap();
        assert_eq!(round_trip::<Tag>(&db, &folder.root).await, "[]\n");
        // More than one batch.
        let tag = |n: u128| {
            let tag = Tag::new().set(Tag::id, Id::new(Uuid::from_u128(n)));
            tag.set(Tag::name, format!("tag {n}"))
        };
        Tag::insert_all((0..1500).rev().map(tag))
            .run()
            .on(&db)
            .await
            .unwrap();
        let text = round_trip::<Tag>(&db, &folder.root).await;
        let names: Vec<_> = text.lines().filter(|line| line.contains("name:")).collect();
        assert_eq!(names.len(), 1500);
        assert_eq!(
            (names[0], names[1499]),
            ("  name: tag 0", "  name: tag 1499")
        );
        db.close().await;
        test_db.drop_db().await;
    })
    .await;
}

/// What the file would lack is named, and the file that is there stays.
#[tokio::test]
async fn a_value_that_would_be_lost_is_an_error() {
    on_each_dialect(|test_db| async move {
        let db = opened(&test_db).await;
        let folder = tree_fs::TreeBuilder::default().drop(true).create().unwrap();
        let path = folder.root.join("rows.yaml");
        std::fs::write(&path, "- id: 1\n").unwrap();
        db::dump::<Nameless>(&db, &path).await.unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "[]\n");
        std::fs::write(&path, "- id: 1\n").unwrap();

        run(
            &db,
            "INSERT INTO dump_animals (id, kind, name) VALUES (1, 'dog', 'Rex')",
        )
        .await;
        let error = db::dump::<Nameless>(&db, &path).await.unwrap_err();
        assert!(error.to_string().contains("`dump_animals.name`"), "{error}");
        let tag = Tag::new().set(Tag::id, Id::new(Uuid::from_u128(1)));
        tag.set(Tag::name, "kept").create().on(&db).await.unwrap();
        let error = db::dump::<Forgetful>(&db, &path).await.unwrap_err();
        assert!(error.to_string().contains("`dump_tags.name`"), "{error}");
        // An error goes to the log, so it does not quote the value.
        let error = db::dump::<Refusing>(&db, &path).await.unwrap_err();
        let error = error.to_string();
        assert!(
            error.contains("`dump_tags.name`") && !error.contains("kept"),
            "{error}"
        );
        let error = db::dump::<Renamed>(&db, &path).await.unwrap_err();
        assert!(error.to_string().contains("a field `label`"), "{error}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "- id: 1\n");
        assert_eq!(std::fs::read_dir(&folder.root).unwrap().count(), 1);

        db::dump::<Ignoring>(&db, &path).await.unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "- id: 1\n  kind: dog\n"
        );
        db.close().await;
        test_db.drop_db().await;
    })
    .await;
}

/// A text key, a key of two columns and no key at all.
#[tokio::test]
async fn every_kind_of_key_comes_back() {
    on_each_dialect(|test_db| async move {
        let db = opened(&test_db).await;
        let folder = tree_fs::TreeBuilder::default().drop(true).create().unwrap();
        for sql in [
            "INSERT INTO dump_countries VALUES ('no', 'Norway'), ('de', 'Germany')",
            "INSERT INTO dump_product_tags VALUES (2, 1, NULL), (1, 9, 'b'), (1, 2, 'a')",
            "INSERT INTO dump_readings VALUES ('a', 1), ('a', 1), ('b', NULL)",
        ] {
            run(&db, sql).await;
        }
        assert_eq!(
            round_trip::<Country>(&db, &folder.root).await,
            "- code: de\n  name: Germany\n- code: no\n  name: Norway\n"
        );
        assert_eq!(
            round_trip::<ProductTag>(&db, &folder.root).await,
            "- product_id: 1\n  tag_id: 2\n  note: a\n- product_id: 1\n  tag_id: 9\n  note: b\n\
             - product_id: 2\n  tag_id: 1\n  note: null\n"
        );
        // Rows that are the same are each a row.
        assert_eq!(
            round_trip::<Reading>(&db, &folder.root).await,
            "- sensor: a\n  value: 1\n- sensor: a\n  value: 1\n- sensor: b\n  value: null\n"
        );
        db.close().await;
        test_db.drop_db().await;
    })
    .await;
}
