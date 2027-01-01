//! Cache keys, `to_param` and secure passwords. `docs/guide/querying.md` §142 is
//! `guide_cache_keys_page`. SQLite always, Postgres when `ORM_PG_URL` is set.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{parameterize, truncate_words, Dialect, Model};

/// `Note`: the plain model. Key name `bm_notes` (struct name pluralised), usec, no versioning.
#[model(table_name = "bm_notes")]
pub struct Note {
    pub id: Id<Note>,
    pub title: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// Rails `self.cache_versioning = true` and `cache_timestamp_format = :number`.
#[model(
    table_name = "bm_notes",
    cache_versioning,
    collection_cache_versioning,
    cache_timestamp_format = number,
    cache_key = "bm/versioned_notes"
)]
pub struct VersionedNote {
    pub id: Id<VersionedNote>,
    pub title: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// Two update columns (`updated_at`, `updated_on`): a record's timestamp is the larger one.
#[model(table_name = "bm_pairs")]
pub struct Pair {
    pub id: Id<Pair>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_on: Option<NaiveDateTime>,
}

#[model(table_name = "bm_firms", to_param = name)]
pub struct Firm {
    pub id: Id<Firm>,
    pub name: Option<String>,
}

#[model(table_name = "bm_plain_firms")]
pub struct Client {
    pub id: Id<Client>,
}

#[model(table_name = "bm_orders", primary_key = (shop_id, id))]
pub struct Order {
    pub shop_id: i64,
    #[column(default)]
    pub id: i64,
}

#[model(table_name = "bm_orders", primary_key = (shop_id, id), param_delimiter = ",")]
pub struct CommaOrder {
    pub shop_id: i64,
    #[column(default)]
    pub id: i64,
}

#[model(table_name = "bm_users")]
pub struct User {
    pub id: Id<User>,
    #[column(secure_token)]
    pub token: String,
    #[column(secure_password(cost = 4))]
    pub password_digest: Option<String>,
    #[column(secure_password(cost = 4))]
    pub recovery_password_digest: Option<String>,
}

const SQLITE_DDL: [&str; 5] = [
    "CREATE TABLE bm_notes (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL, created_at TEXT NOT NULL, updated_at TEXT NOT NULL)",
    "CREATE TABLE bm_pairs (id INTEGER PRIMARY KEY AUTOINCREMENT, updated_at TEXT, updated_on TEXT)",
    "CREATE TABLE bm_firms (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT)",
    "CREATE TABLE bm_orders (shop_id INTEGER NOT NULL, id INTEGER NOT NULL, PRIMARY KEY (shop_id, id))",
    "CREATE TABLE bm_users (id INTEGER PRIMARY KEY AUTOINCREMENT, token TEXT NOT NULL, password_digest TEXT, recovery_password_digest TEXT)",
];

const POSTGRES_DDL: [&str; 10] = [
    "DROP TABLE IF EXISTS bm_notes",
    "DROP TABLE IF EXISTS bm_pairs",
    "DROP TABLE IF EXISTS bm_firms",
    "DROP TABLE IF EXISTS bm_orders",
    "DROP TABLE IF EXISTS bm_users",
    "CREATE TABLE bm_notes (id bigserial PRIMARY KEY, title text NOT NULL, created_at timestamptz NOT NULL, updated_at timestamptz NOT NULL)",
    "CREATE TABLE bm_pairs (id bigserial PRIMARY KEY, updated_at timestamp, updated_on timestamp)",
    "CREATE TABLE bm_firms (id bigserial PRIMARY KEY, name text)",
    "CREATE TABLE bm_orders (shop_id bigint NOT NULL, id bigint NOT NULL, PRIMARY KEY (shop_id, id))",
    "CREATE TABLE bm_users (id bigserial PRIMARY KEY, token text NOT NULL, password_digest text, recovery_password_digest text)",
];

type Log = Arc<Mutex<Vec<String>>>;

fn record(db: &Db) -> Log {
    let log: Log = Arc::default();
    let sink = log.clone();
    db.on_statement(move |e| {
        if !e.is_transaction_control() {
            sink.lock().unwrap().push(e.sql().to_owned());
        }
    });
    log
}

fn take(log: &Log) -> Vec<String> {
    std::mem::take(&mut *log.lock().unwrap())
}

#[test]
fn parameterize_and_truncate() {
    assert_eq!(
        parameterize("Flamboyant Software, Inc."),
        "flamboyant-software-inc"
    );
    assert_eq!(
        parameterize("Huey, Dewey, & Louie LLC"),
        "huey-dewey-louie-llc"
    );
    assert_eq!(parameterize("Crème Brûlée"), "creme-brulee");
    assert_eq!(parameterize("Łódź Škoda"), "lodz-skoda");
    assert_eq!(
        parameterize("Þór ŉ ẞ Œuvre Ĳ 3×4"),
        "thor-n-ss-oeuvre-ij-3x4"
    );
    assert_eq!(parameterize("Cre\u{300}me"), "creme");
    // Rails squeezes a run of separators, a `-` of the text included.
    assert_eq!(parameterize("a - b"), "a-b");
    assert_eq!(parameterize("--A_b & c--d__"), "a_b-c-d__");
    assert_eq!(parameterize("戦場ヶ原 ひたぎ"), "");
    assert_eq!(
        truncate_words("david-heinemeier-hansson", 20),
        "david-heinemeier"
    );
    assert_eq!(truncate_words("david-heinemeierhansson", 20), "david");
    assert_eq!(
        truncate_words("door-to-door-wash-n-fold-service", 20),
        "door-to-door-wash-n"
    );
    assert_eq!(truncate_words("short", 20), "short");
}

#[test]
#[allow(clippy::assertions_on_constants)]
fn model_settings_are_consts() {
    assert_eq!(<Note as Model>::CACHE_KEY_NAME, "notes");
    assert_eq!(
        <VersionedNote as Model>::CACHE_KEY_NAME,
        "bm/versioned_notes"
    );
    const { assert!(<VersionedNote as Model>::CACHE_VERSIONING) };
    const { assert!(!<Note as Model>::CACHE_VERSIONING) };
    assert_eq!(<CommaOrder as Model>::PARAM_DELIMITER, ",");
    assert_eq!(<Order as Model>::PARAM_DELIMITER, "_");
}

async fn guide_cache_keys_page(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let log = record(db);

    // A record: "<name>/<id>-<timestamp>", the timestamp the largest updated column in UTC.
    let note = Note::new().set(Note::title, "a").create().on(db).await?;
    let stamp = note.updated_at.format("%Y%m%d%H%M%S%6f").to_string();
    assert_eq!(note.cache_key(), format!("notes/{}-{stamp}", note.id.get()));
    assert_eq!(note.cache_version(), None);
    assert_eq!(note.cache_key_with_version(), note.cache_key());
    let again = Note::find(note.id).on(db).await?;
    assert_eq!(again.cache_key(), note.cache_key());

    // `cache_versioning`: the key is stable, the version carries the timestamp.
    let versioned = VersionedNote::find(Id::new(*note.id.get())).on(db).await?;
    let seconds = note.updated_at.format("%Y%m%d%H%M%S").to_string();
    assert_eq!(
        versioned.cache_key(),
        format!("bm/versioned_notes/{}", note.id.get())
    );
    assert_eq!(versioned.cache_version(), Some(seconds.clone()));
    assert_eq!(
        versioned.cache_key_with_version(),
        format!("bm/versioned_notes/{}-{seconds}", note.id.get())
    );

    // The larger of two update columns.
    let early = NaiveDateTime::parse_from_str("2026-01-02 03:04:05", "%Y-%m-%d %H:%M:%S").unwrap();
    let late = NaiveDateTime::parse_from_str("2026-01-02 04:04:05", "%Y-%m-%d %H:%M:%S").unwrap();
    let pair = Pair::new()
        .set(Pair::updated_at, early)
        .set(Pair::updated_on, late)
        .create()
        .on(db)
        .await?;
    assert_eq!(
        pair.cache_key(),
        format!("pairs/{}-20260102040405000000", pair.id.get())
    );
    let blank = Pair::new().create().on(db).await?;
    let blank = blank
        .change()
        .set(Pair::updated_at, None::<NaiveDateTime>)
        .set(Pair::updated_on, None::<NaiveDateTime>)
        .no_touch()
        .update()
        .on(db)
        .await?;
    assert_eq!(blank.cache_key(), format!("pairs/{}", blank.id.get()));

    // A collection: one statement, "<name>/query-<md5>-<size>-<timestamp>".
    Note::new().set(Note::title, "b").create().on(db).await?;
    take(&log);
    let key = Note::query().cache_key().on(db).await?;
    let sent = take(&log);
    assert_eq!(sent.len(), 1);
    assert!(
        sent[0].starts_with(r#"SELECT COUNT(*), MAX("bm_notes"."updated_at") FROM "bm_notes""#),
        "{}",
        sent[0]
    );
    let parts: Vec<&str> = key.splitn(3, '-').collect();
    assert_eq!(parts[0], "notes/query");
    assert_eq!(parts[1].len(), 32);
    assert!(parts[1].chars().all(|c| c.is_ascii_hexdigit()));
    assert!(
        key.ends_with(&format!("-2-{}", parts[2].rsplit('-').next().unwrap())),
        "{key}"
    );
    // A limit or offset reads a derived table; an empty window is `-0`.
    take(&log);
    let windowed = Note::query()
        .order(Note::id.desc())
        .limit(1)
        .cache_key()
        .on(db)
        .await?;
    assert!(take(&log)[0].contains("subquery_for_cache_key"));
    assert!(windowed.contains("-1-"), "{windowed}");
    let empty = Note::query()
        .filter(Note::title.eq("none"))
        .cache_key()
        .on(db)
        .await?;
    assert!(empty.ends_with("-0"), "{empty}");

    // `collection_cache_versioning`: a stable key and no statement; the version is the size and time.
    take(&log);
    let stable = VersionedNote::query().cache_key().on(db).await?;
    assert!(take(&log).is_empty());
    assert!(!stable.contains("-2"), "{stable}");
    let version = VersionedNote::query()
        .cache_version()
        .on(db)
        .await?
        .unwrap();
    assert!(version.starts_with("2-"), "{version}");
    assert_eq!(Note::query().cache_version().on(db).await?, None);

    // A loaded query answers from its rows.
    let loaded = Note::query()
        .filter(Note::title.ne("zzz"))
        .load_keyed()
        .on(db)
        .await?;
    take(&log);
    let loaded_key = loaded.cache_key();
    assert!(take(&log).is_empty());
    assert_eq!(
        loaded_key,
        Note::query()
            .filter(Note::title.ne("zzz"))
            .cache_key()
            .on(db)
            .await?
    );

    // `to_param`.
    let firm = Firm::new()
        .set(Firm::name, "Flamboyant Software")
        .create()
        .on(db)
        .await?;
    assert_eq!(
        firm.to_param(),
        format!("{}-flamboyant-software", firm.id.get())
    );
    let nameless = Firm::new().create().on(db).await?;
    assert_eq!(nameless.to_param(), nameless.id.get().to_string());
    assert_eq!(Client::query().build(Client::new()).to_param(), None);
    assert_eq!(
        Order::query()
            .build(Order::new().set(Order::shop_id, 1).set(Order::id, 123))
            .to_param(),
        Some("1_123".to_owned())
    );
    assert_eq!(
        CommaOrder::query()
            .build(
                CommaOrder::new()
                    .set(CommaOrder::shop_id, 1)
                    .set(CommaOrder::id, 123)
            )
            .to_param(),
        Some("1,123".to_owned())
    );
    assert_eq!(
        Order::query()
            .build(Order::new().set(Order::shop_id, 1))
            .to_param(),
        None
    );

    // A secure password: the digest column hashes, `authenticate` and `authenticate_by` verify.
    let digest = User::password_digest.digest("abc123").unwrap();
    let user = User::new()
        .set(User::password_digest, digest)
        .set(
            User::recovery_password_digest,
            User::recovery_password_digest.digest("123abc").unwrap(),
        )
        .create()
        .on(db)
        .await?;
    assert!(User::password_digest
        .authenticate(&user, "abc123")
        .is_some());
    assert!(User::password_digest.authenticate(&user, "wrong").is_none());
    let found = User::query()
        .authenticate_by(
            User::token.eq(user.token.clone()),
            password(User::password_digest, "abc123"),
        )
        .on(db)
        .await?;
    assert_eq!(found.map(|u| u.id), Some(user.id));
    let both =
        password(User::password_digest, "abc123").and(User::recovery_password_digest, "123abc");
    assert!(User::query()
        .authenticate_by(User::token.eq(user.token.clone()), both)
        .on(db)
        .await?
        .is_some());
    let wrong =
        password(User::password_digest, "abc123").and(User::recovery_password_digest, "nope");
    assert!(User::query()
        .authenticate_by(User::token.eq(user.token.clone()), wrong)
        .on(db)
        .await?
        .is_none());
    // The first password wrong, the second right: still no match (every password is checked).
    let first_wrong =
        password(User::password_digest, "nope").and(User::recovery_password_digest, "123abc");
    assert!(User::query()
        .authenticate_by(User::token.eq(user.token.clone()), first_wrong)
        .on(db)
        .await?
        .is_none());
    // Equal work (the time of `authenticate_by` must not tell a missing record from a found one):
    // one digest per password whether the record is found or not, none when a password is NULL.
    // The equal-work property is pinned by `password::equal_work_tests` inside loco-orm.
    // Over 72 bytes is a validation error, not a silent cut.
    let long = "x".repeat(73);
    assert!(User::password_digest.digest(&long).is_err());
    assert!(User::password_digest.digest(&"x".repeat(72)).is_ok());
    // A stored cost over the ceiling never matches.
    assert!(!loco_orm::password::verify(
        "$2b$31$aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        "x"
    ));
    take(&log);
    let none = User::query()
        .authenticate_by(
            User::token.eq(user.token.clone()),
            password(User::password_digest, None::<&str>),
        )
        .on(db)
        .await?;
    assert!(none.is_none() && take(&log).is_empty());
    let blank = User::query()
        .authenticate_by(
            User::token.eq(user.token.clone()),
            password(User::password_digest, ""),
        )
        .on(db)
        .await?;
    assert!(blank.is_none() && take(&log).is_empty());
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    guide_cache_keys_page(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("bm_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    guide_cache_keys_page(&db, &POSTGRES_DDL).await?;
    for table in ["bm_notes", "bm_pairs", "bm_firms", "bm_orders", "bm_users"] {
        raw::execute(&format!("DROP TABLE {table}"))
            .run()
            .on(&db)
            .await?;
    }
    Ok(())
}

#[test]
fn dialects_are_the_two_we_run() {
    assert_ne!(Dialect::Sqlite, Dialect::Postgres);
}

/// SPEC §12 row 35: the literals each dialect prints for what Rails' `quoted_true`, `quoted_false`
/// and `quote_string` return. A boolean is `TRUE`/`FALSE` on both, as Rails 8.1 writes it (D6151). A
/// backslash stays single (it is not an escape in a standard-conforming string).
#[test]
fn inline_literals_per_dialect() {
    for dialect in [Dialect::Sqlite, Dialect::Postgres] {
        let t = Note::query()
            .select(loco_orm::sql::val(true))
            .to_sql_inline(dialect)
            .unwrap();
        let f = Note::query()
            .select(loco_orm::sql::val(false))
            .to_sql_inline(dialect)
            .unwrap();
        assert_eq!(t, r#"SELECT TRUE FROM "bm_notes""#);
        assert_eq!(f, r#"SELECT FALSE FROM "bm_notes""#);
        let s = Note::query()
            .select(loco_orm::sql::val("a\\b'c".to_owned()))
            .to_sql_inline(dialect)
            .unwrap();
        assert_eq!(s, r#"SELECT 'a\b''c' FROM "bm_notes""#);
    }
}
