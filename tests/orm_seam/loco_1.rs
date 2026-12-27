//! Rows and tables that Loco 1.x wrote, read by the models of this version.

use loco_orm::migrate::{Migrations, Migrator};
use loco_orm::{raw, Db};
use loco_rs::prelude::*;

use super::{convert_sqlite_values, Dialect, TestDb};

#[model(crate = loco_rs::orm)]
pub struct User {
    pub id: Id<User>,
    pub pid: Uuid,
    pub reset_sent_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

async fn exec(db: &Db, sql: &str) {
    raw::execute(sql).run().on(db).await.unwrap();
}

fn at(rfc3339: &str) -> Timestamp {
    rfc3339.parse().unwrap()
}

/// The migration is the one the upgrade guide tells people to copy.
#[test]
fn the_upgrade_guide_has_this_conversion() {
    let guide = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/website/src/content/docs/docs/extras/upgrades.md"
    ))
    .unwrap();
    assert!(guide.contains(include_str!("convert_sqlite_values.rs").trim_end()));
}

/// SQLite: 1.x wrote RFC 3339 text, bare times and 16-byte UUIDs.
#[tokio::test]
async fn converted_sqlite_values_are_read_and_compared_like_new_ones() {
    let test_db = TestDb::new(Dialect::Sqlite).await.unwrap();
    let db = Db::connect(&test_db.uri).await.unwrap();
    for sql in [
        "CREATE TABLE users (id integer PRIMARY KEY, pid uuid_text NOT NULL, \
         reset_sent_at text, created_at text NOT NULL, updated_at text NOT NULL, \
         email_verification_sent_at text, email_verified_at text, magic_link_expiration text)",
        "CREATE TABLE posts (id integer PRIMARY KEY, created_at text, updated_at text, \
         published_at text)",
        "CREATE TABLE shops (id integer PRIMARY KEY, opens_at text)",
        "INSERT INTO users (id, pid, reset_sent_at, created_at, updated_at) VALUES \
         (1, x'67e5504410b1426f9247bb680e5fe0c8', NULL, \
          '2024-03-05T09:07:08.5+03:00', '2024-03-05 06:07:08'), \
         (2, x'00000000000000000000000000000001', '2024-03-05T23:30:00-02:00', \
          '2024-03-05T06:07:09+00:00', '2024-03-05T06:07:08.123456789+00:00')",
        "INSERT INTO posts VALUES (1, 'not a date', '', '2024-03-05T06:07:08.000+00:00')",
        "INSERT INTO shops VALUES (1, '06:07:08'), (2, '06:07:08.5'), (3, NULL)",
    ] {
        exec(&db, sql).await;
    }

    let convert = || Migrations::new().add(1, "convert", convert_sqlite_values::Migration);
    let mut after_first = None;
    for _ in 0..2 {
        exec(&db, "DROP TABLE IF EXISTS schema_migrations").await;
        Migrator::new(&db, convert()).up().await.unwrap();
        let rows: Vec<(String, Option<String>, String, String)> =
            raw::query("SELECT pid, reset_sent_at, created_at, updated_at FROM users ORDER BY id")
                .all()
                .on(&db)
                .await
                .unwrap();
        let posts: Vec<(String, String, String)> =
            raw::query("SELECT created_at, updated_at, published_at FROM posts")
                .all()
                .on(&db)
                .await
                .unwrap();
        let shops: Vec<(Option<String>,)> = raw::query("SELECT opens_at FROM shops ORDER BY id")
            .all()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(rows[0].0, "67e55044-10b1-426f-9247-bb680e5fe0c8");
        assert_eq!(rows[0].2, "2024-03-05 06:07:08.500000");
        assert_eq!(rows[0].3, "2024-03-05 06:07:08");
        assert_eq!(rows[1].1.as_deref(), Some("2024-03-06 01:30:00"));
        assert_eq!(rows[1].3, "2024-03-05 06:07:08.123456");
        assert_eq!(
            posts,
            [(
                "not a date".into(),
                String::new(),
                "2024-03-05 06:07:08".into()
            )]
        );
        assert_eq!(
            shops,
            [
                (Some("2000-01-01 06:07:08".into()),),
                (Some("2000-01-01 06:07:08.500000".into()),),
                (None,)
            ]
        );
        let now = format!("{rows:?}{posts:?}{shops:?}");
        assert_eq!(*after_first.get_or_insert(now.clone()), now);
    }

    let created = |from: &str, to: &str| {
        User::query()
            .filter(User::created_at.ge(at(from)) & User::created_at.lt(at(to)))
            .order(User::id)
    };
    let found = created("2024-03-05T06:07:08Z", "2024-03-05T06:07:09Z")
        .all()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].created_at, at("2024-03-05T06:07:08.5Z"));
    let pid = Uuid::from_u128(1);
    let user = User::find_by(User::pid.eq(pid))
        .on(&db)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(user.reset_sent_at, Some(at("2024-03-06T01:30:00Z")));
    db.close().await;
    test_db.drop_db().await;
}

/// Every place an app looks at its database says that old values are there, until the migration
/// has converted them.
#[tokio::test]
async fn unconverted_sqlite_values_are_reported() {
    use loco_rs::{db, doctor};

    let test_db = TestDb::new(Dialect::Sqlite).await.unwrap();
    let db = Db::connect(&test_db.uri).await.unwrap();
    for sql in [
        "CREATE TABLE seaql_migrations (version varchar NOT NULL PRIMARY KEY, \
         applied_at bigint NOT NULL)",
        "CREATE TABLE users (id integer PRIMARY KEY, pid uuid_text NOT NULL, \
         reset_sent_at timestamp_with_timezone_text, \
         email_verification_sent_at timestamp_with_timezone_text, \
         email_verified_at timestamp_with_timezone_text, \
         magic_link_expiration timestamp_with_timezone_text, \
         created_at timestamp_with_timezone_text NOT NULL DEFAULT CURRENT_TIMESTAMP, \
         updated_at timestamp_with_timezone_text NOT NULL DEFAULT CURRENT_TIMESTAMP)",
        "INSERT INTO users (pid, reset_sent_at) VALUES \
         (x'67e5504410b1426f9247bb680e5fe0c8', '2026-12-23T09:16:06.478483745+00:00')",
        "CREATE TABLE posts (id integer PRIMARY KEY, created_at text, updated_at text, \
         published_at text)",
        "CREATE TABLE shops (id integer PRIMARY KEY, opens_at time_text)",
        "INSERT INTO shops (opens_at) VALUES ('06:07:08.500')",
        // The queue still writes this form.
        "CREATE TABLE sqlt_loco_queue (id TEXT, run_at TIMESTAMP)",
        "INSERT INTO sqlt_loco_queue VALUES ('a', '2024-03-05T06:07:08+00:00')",
    ] {
        exec(&db, sql).await;
    }

    let message = db::unconverted_values(&db).await.unwrap().unwrap();
    assert!(
        message.starts_with("shops.opens_at, users.pid, users.reset_sent_at hold values"),
        "{message}"
    );
    let config = test_db.config().database;
    let check = doctor::check_db(&config).await;
    assert_eq!(check.status, doctor::CheckStatus::NotOk);
    assert_eq!(check.description, Some(message));

    let convert = Migrations::new().add(1, "convert", convert_sqlite_values::Migration);
    Migrator::new(&db, convert).up().await.unwrap();
    assert_eq!(db::unconverted_values(&db).await.unwrap(), None);
    assert_eq!(
        doctor::check_db(&config).await.status,
        doctor::CheckStatus::Ok
    );
    db.close().await;
    test_db.drop_db().await;
}

/// A table of an app older than 1.0: 32-bit keys, and timestamps without a time zone.
#[model(crate = loco_rs::orm)]
#[belongs_to(user: OldUser)]
pub struct OldNote {
    pub id: Id<OldNote>,
    pub user_id: Id<OldUser>,
    pub views: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(crate = loco_rs::orm)]
pub struct OldUser {
    pub id: Id<OldUser>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[tokio::test]
async fn postgres_columns_of_an_older_app_are_read_and_written() {
    let Some(test_db) = TestDb::new(Dialect::Postgres).await else {
        eprintln!("skipping: ORM_PG_URL is not set");
        return;
    };
    let db = Db::connect(&test_db.uri).await.unwrap();
    for sql in [
        "CREATE TABLE old_users (id serial PRIMARY KEY, \
         created_at timestamp NOT NULL DEFAULT CURRENT_TIMESTAMP, updated_at timestamp NOT NULL)",
        "CREATE TABLE old_notes (id serial PRIMARY KEY, \
         user_id integer NOT NULL REFERENCES old_users (id), views integer NOT NULL, \
         created_at timestamp NOT NULL, updated_at timestamp NOT NULL)",
        "INSERT INTO old_users (created_at, updated_at) \
         VALUES ('2024-03-05 06:07:08.5', '2024-03-05 06:07:08.5')",
        "INSERT INTO old_notes (user_id, views, created_at, updated_at) \
         VALUES (1, 7, '2024-03-05 06:07:08.5', '2024-03-05 06:07:08.5')",
    ] {
        exec(&db, sql).await;
    }

    let since = |t: &str| OldNote::query().filter(OldNote::created_at.ge(at(t)));
    let note = since("2024-03-05T06:07:08.5Z")
        .first()
        .on(&db)
        .await
        .unwrap()
        .unwrap();
    assert_eq!((note.id, note.views), (Id::new(1), 7));
    assert_eq!(note.created_at, at("2024-03-05T06:07:08.5Z"));
    assert_eq!(
        since("2024-03-05T06:07:09Z").count().on(&db).await.unwrap(),
        0
    );

    let user = OldUser::find(note.user_id).on(&db).await.unwrap();
    let new = OldNote::create(
        OldNote::new()
            .set(OldNote::user_id, user.id)
            .set(OldNote::views, 8),
    )
    .on(&db)
    .await
    .unwrap();
    assert_eq!(OldNote::find(new.id).on(&db).await.unwrap(), new);
    db.close().await;
    test_db.drop_db().await;
}
