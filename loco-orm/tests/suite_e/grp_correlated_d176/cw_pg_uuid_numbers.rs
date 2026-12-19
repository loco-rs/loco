//! Native tests for the `adapters/postgresql/{uuid,numbers}_test.rb` rows that the audit lists
//! as PARTIAL (oracle-trace only). SQLite always; PostgreSQL when `ORM_PG_URL` is set.
//!
//! Rails' invalid-UUID rows (`"foobar"` assigned to a uuid attribute) cannot be expressed
//! here: a `Uuid` field only ever holds a valid uuid, so the premise is impossible by type.
//! Those tests assert the closest typed equivalent (the parse refuses the text, and the
//! column and the stored row stay as they were).

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use loco_orm::error::ErrorKind;
use loco_orm::migrate::reflect::DbColumnType;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::types::LogicalType;
use loco_orm::Dialect;

/// The tests share table names on PostgreSQL, so they take turns there.
static PG_LOCK: scratch::Serial = scratch::Serial::new("cw_pg_uuid_numbers_PG_LOCK");

async fn sqlite() -> Db {
    Db::connect("sqlite::memory:").await.unwrap()
}

async fn pg() -> Option<Db> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("cw_pg_uuid_numbers: ORM_PG_URL is not set; the Postgres run is skipped");
        return None;
    };
    Some(Db::connect(&url).await.unwrap())
}

async fn ddl(db: &Db, statements: &[&str]) {
    for s in statements {
        raw::execute(s).run().on(db).await.unwrap();
    }
}

// ---------------------------------------------------------------- UUIDType (uuid_data_type)

#[model(table_name = "cw_uuid_types")]
pub struct UuidType {
    pub id: Id<UuidType>,
    pub guid: Option<Uuid>,
}

const UT_SQLITE: &str =
    "CREATE TABLE cw_uuid_types (id INTEGER PRIMARY KEY AUTOINCREMENT, guid TEXT)";
const UT_PG: [&str; 2] = [
    "DROP TABLE IF EXISTS cw_uuid_types CASCADE",
    "CREATE TABLE cw_uuid_types (id bigserial PRIMARY KEY, guid uuid)",
];

/// Rails `test_data_type_of_uuid_types`: the `guid` column is of type uuid, sql type `uuid`,
/// not an array, and its type is not binary.
#[tokio::test]
async fn data_type_of_uuid_types() {
    let _turn = PG_LOCK.lock().await;
    // The model's column is the uuid logical type, not bytes, on every backend.
    let guid = UuidType::COLUMNS.iter().find(|c| c.name == "guid").unwrap();
    assert_eq!(guid.logical, LogicalType::Uuid);
    assert_ne!(guid.logical, LogicalType::Bytes);

    if let Some(db) = pg().await {
        ddl(&db, &UT_PG).await;
        let cols = db.schema().columns("cw_uuid_types").await.unwrap();
        let col = cols.iter().find(|c| c.name == "guid").unwrap();
        assert_eq!(col.ty, DbColumnType::Guid);
        assert_eq!(col.sql_type, "uuid");
        assert!(!col.array);
        let row = UuidType::new()
            .set(UuidType::guid, Uuid::new_v4())
            .create()
            .on(&db)
            .await
            .unwrap();
        assert!(UuidType::find(row.id).on(&db).await.unwrap().guid.is_some());
    }
}

/// Rails `test_invalid_uuid_dont_modify_before_type_cast` (`UUIDType.new(guid: "foobar")`
/// keeps `guid_before_type_cast == "foobar"`). A typed `Uuid` cannot hold "foobar": the
/// closest equivalent is that parsing refuses it, and an unassigned draft's column stays
/// unset (no value is invented), both before and after the insert.
#[tokio::test]
async fn invalid_uuid_dont_modify_before_type_cast() {
    let _turn = PG_LOCK.lock().await;
    assert!("foobar".parse::<Uuid>().is_err());
    assert!("".parse::<Uuid>().is_err());
    let valid = "a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11";
    // A valid text keeps its value through the parse.
    assert_eq!(valid.parse::<Uuid>().unwrap().to_string(), valid);

    let db = sqlite().await;
    ddl(&db, &[UT_SQLITE]).await;
    let draft = UuidType::new();
    let row = draft.create().on(&db).await.unwrap();
    assert_eq!(row.guid, None);
    assert_eq!(UuidType::find(row.id).on(&db).await.unwrap().guid, None);
}

/// Rails `test_invalid_uuid_dont_match_to_nil`: with a row whose guid is NULL,
/// `where(guid: "")` and `where(guid: "foobar")` match nothing. Typed: the invalid texts do
/// not parse, so they cannot be bound; the nil uuid (the only "empty-looking" uuid) does not
/// match the NULL row either, while `is_null` does.
#[tokio::test]
async fn invalid_uuid_dont_match_to_nil() {
    let _turn = PG_LOCK.lock().await;
    async fn check(db: &Db) {
        UuidType::new().create().on(db).await.unwrap();
        assert!("".parse::<Uuid>().is_err() && "foobar".parse::<Uuid>().is_err());
        assert_eq!(
            UuidType::filter(UuidType::guid.eq(Uuid::nil()))
                .count()
                .on(db)
                .await
                .unwrap(),
            0
        );
        assert_eq!(
            UuidType::filter(UuidType::guid.is_null())
                .count()
                .on(db)
                .await
                .unwrap(),
            1
        );
    }
    let db = sqlite().await;
    ddl(&db, &[UT_SQLITE]).await;
    check(&db).await;
    if let Some(db) = pg().await {
        ddl(&db, &UT_PG).await;
        check(&db).await;
    }
}

/// Rails `test_uuid_change_format_does_not_mark_dirty`: assigning the same uuid in another
/// spelling (upper case, braced) leaves the record unchanged. Typed: every spelling parses
/// to one `Uuid`, so assigning it is no change; a different uuid is.
#[tokio::test]
async fn uuid_change_format_does_not_mark_dirty() {
    let _turn = PG_LOCK.lock().await;
    async fn check(db: &Db) {
        let id = "a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11";
        let model = UuidType::new()
            .set(UuidType::guid, id.parse::<Uuid>().unwrap())
            .create()
            .on(db)
            .await
            .unwrap();
        let model = UuidType::find(model.id).on(db).await.unwrap();

        let upper: Uuid = id.to_uppercase().parse().unwrap();
        let braced: Uuid = format!("{{{id}}}").parse().unwrap();
        let simple: Uuid = id.replace('-', "").parse().unwrap();
        for spelling in [upper, braced, simple] {
            assert!(!model
                .clone()
                .change()
                .set(UuidType::guid, spelling)
                .has_changes_to_save());
        }
        assert!(model
            .clone()
            .change()
            .set(UuidType::guid, Uuid::new_v4())
            .has_changes_to_save());
    }
    let db = sqlite().await;
    ddl(&db, &[UT_SQLITE]).await;
    check(&db).await;
    if let Some(db) = pg().await {
        ddl(&db, &UT_PG).await;
        check(&db).await;
    }
}

// ---------------------------------------------------------------- uniqueness

#[model(table_name = "cw_uuid_uniq")]
pub struct UuidUniq {
    pub id: Id<UuidUniq>,
    #[validate(uniqueness(case_insensitive))]
    pub guid: Uuid,
}

/// Rails `test_uniqueness_validation_ignores_uuid`: `validates :guid, uniqueness:
/// { case_sensitive: false }` on a uuid column still finds the duplicate (the case-insensitive
/// comparison must not break on a uuid-typed column).
#[tokio::test]
async fn uniqueness_validation_ignores_uuid() {
    let _turn = PG_LOCK.lock().await;
    async fn check(db: &Db) {
        let guid: Uuid = "a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11".parse().unwrap();
        let record = UuidUniq::new()
            .set(UuidUniq::guid, guid)
            .create()
            .on(db)
            .await
            .unwrap();
        assert_ne!(record.guid, Uuid::nil()); // a real uuid is under test
        let err = UuidUniq::new()
            .set(UuidUniq::guid, record.guid)
            .validate_with()
            .on(db)
            .await
            .unwrap_err();
        let Error::Validation(errors) = &err else {
            panic!("not a validation error: {err:?}");
        };
        assert_eq!(
            errors.kinds_on(UuidUniq::guid).cloned().collect::<Vec<_>>(),
            [ErrorKind::Taken]
        );
        let other = UuidUniq::new()
            .set(UuidUniq::guid, Uuid::new_v4())
            .validate_with()
            .on(db)
            .await;
        assert!(other.is_ok(), "{other:?}");
    }
    let db = sqlite().await;
    ddl(
        &db,
        &["CREATE TABLE cw_uuid_uniq (id INTEGER PRIMARY KEY AUTOINCREMENT, guid TEXT NOT NULL)"],
    )
    .await;
    check(&db).await;
    if let Some(db) = pg().await {
        ddl(
            &db,
            &[
                "DROP TABLE IF EXISTS cw_uuid_uniq CASCADE",
                "CREATE TABLE cw_uuid_uniq (id bigserial PRIMARY KEY, guid uuid NOT NULL)",
            ],
        )
        .await;
        check(&db).await;
    }
}

// ---------------------------------------------------------------- id default override

#[model(table_name = "cw_uuid_nodef")]
pub struct NoDefault {
    #[primary_key]
    pub id: Uuid,
    pub name: String,
}

/// Rails `PostgresqlUUIDTestNilDefault#test_id_allows_default_override_via_nil`: a uuid
/// primary key declared with `default: nil` has no column default in the database
/// (`pg_get_expr` is NULL). Here: the reflected default is `None` and an insert that names no
/// key is refused rather than filled in. PostgreSQL only.
#[tokio::test]
async fn id_allows_default_override_via_nil() {
    let _turn = PG_LOCK.lock().await;
    let id = NoDefault::COLUMNS.iter().find(|c| c.name == "id").unwrap();
    assert!(id.primary_key);

    let Some(db) = pg().await else { return };
    assert_eq!(db.dialect(), Dialect::Postgres);
    ddl(
        &db,
        &[
            "DROP TABLE IF EXISTS cw_uuid_nodef CASCADE",
            "CREATE TABLE cw_uuid_nodef (id uuid PRIMARY KEY, name text)",
        ],
    )
    .await;
    let cols = db.schema().columns("cw_uuid_nodef").await.unwrap();
    let col = cols.iter().find(|c| c.name == "id").unwrap();
    assert!(col.default.is_none(), "{:?}", col.default);
    // The database's own view, as the Rails test reads it.
    let (default,) = raw::query::<(Option<String>,)>(
        "SELECT pg_get_expr(d.adbin, d.adrelid) FROM pg_attribute a \
         LEFT OUTER JOIN pg_attrdef d ON a.attrelid = d.adrelid AND a.attnum = d.adnum \
         WHERE a.attname = 'id' AND a.attrelid = 'cw_uuid_nodef'::regclass",
    )
    .one()
    .on(&db)
    .await
    .unwrap();
    assert_eq!(default, None);
    // No key and no default: the insert is refused.
    assert!(NoDefault::new()
        .set(NoDefault::name, "x")
        .create()
        .on(&db)
        .await
        .is_err());
    let id = Uuid::new_v4();
    assert_eq!(
        NoDefault::new()
            .set(NoDefault::id, id)
            .set(NoDefault::name, "x")
            .create()
            .on(&db)
            .await
            .unwrap()
            .id,
        id
    );
}

// ---------------------------------------------------------------- disable_joins with uuid keys

#[model(table_name = "cw_uuid_forums")]
#[has_many(posts: Post)]
#[has_many(comments: Comment, through = posts, source = comments)]
#[has_many(comments_without_joins: Comment, through = posts, source = comments, disable_joins)]
pub struct Forum {
    #[primary_key]
    pub id: Uuid,
    pub name: Option<String>,
}

#[model(table_name = "cw_uuid_posts")]
#[belongs_to(forum: Forum)]
#[has_many(comments: Comment)]
pub struct Post {
    #[primary_key]
    pub id: Uuid,
    pub forum_id: Option<Uuid>,
    pub title: Option<String>,
}

#[model(table_name = "cw_uuid_comments")]
#[belongs_to(post: Post)]
pub struct Comment {
    #[primary_key]
    pub id: Uuid,
    pub post_id: Option<Uuid>,
    pub content: Option<String>,
}

/// Rails `test_uuid_primary_key_and_disable_joins_with_delegate_cache`: a forum with two
/// posts (2 and 3 comments); the `disable_joins` has_many-through over uuid keys returns all
/// five comments, ordered by id, one statement per link.
#[tokio::test]
async fn uuid_primary_key_and_disable_joins_with_delegate_cache() {
    let _turn = PG_LOCK.lock().await;
    async fn check(db: &Db) {
        let forum = Forum::new()
            .set(Forum::id, Uuid::new_v4())
            .create()
            .on(db)
            .await
            .unwrap();
        let mut expected = Vec::new();
        for n in [2, 3] {
            let post = Post::new()
                .set(Post::id, Uuid::new_v4())
                .set(Post::forum_id, forum.id)
                .create()
                .on(db)
                .await
                .unwrap();
            for _ in 0..n {
                let c = Comment::new()
                    .set(Comment::id, Uuid::new_v4())
                    .set(Comment::post_id, post.id)
                    .create()
                    .on(db)
                    .await
                    .unwrap();
                expected.push(c.id);
            }
        }
        // A comment on another forum's post must not leak in.
        let stray = Post::new()
            .set(Post::id, Uuid::new_v4())
            .create()
            .on(db)
            .await
            .unwrap();
        Comment::new()
            .set(Comment::id, Uuid::new_v4())
            .set(Comment::post_id, stray.id)
            .create()
            .on(db)
            .await
            .unwrap();

        expected.sort();
        let mut got: Vec<Uuid> = forum
            .related(Forum::comments_without_joins)
            .order(Comment::id.asc())
            .all()
            .on(db)
            .await
            .unwrap()
            .into_iter()
            .map(|c| c.id)
            .collect();
        assert_eq!(got, expected);
        got.clear();
        // The joined form agrees.
        let mut joined: Vec<Uuid> = forum
            .related(Forum::comments)
            .all()
            .on(db)
            .await
            .unwrap()
            .into_iter()
            .map(|c| c.id)
            .collect();
        joined.sort();
        assert_eq!(joined, expected);
    }
    let db = sqlite().await;
    ddl(
        &db,
        &[
            "CREATE TABLE cw_uuid_forums (id TEXT PRIMARY KEY, name TEXT)",
            "CREATE TABLE cw_uuid_posts (id TEXT PRIMARY KEY, forum_id TEXT, title TEXT)",
            "CREATE TABLE cw_uuid_comments (id TEXT PRIMARY KEY, post_id TEXT, content TEXT)",
        ],
    )
    .await;
    check(&db).await;
    if let Some(db) = pg().await {
        ddl(
            &db,
            &[
                "DROP TABLE IF EXISTS cw_uuid_comments CASCADE",
                "DROP TABLE IF EXISTS cw_uuid_posts CASCADE",
                "DROP TABLE IF EXISTS cw_uuid_forums CASCADE",
                "CREATE TABLE cw_uuid_forums (id uuid PRIMARY KEY DEFAULT gen_random_uuid(), name text)",
                "CREATE TABLE cw_uuid_posts (id uuid PRIMARY KEY DEFAULT gen_random_uuid(), forum_id uuid, title text)",
                "CREATE TABLE cw_uuid_comments (id uuid PRIMARY KEY DEFAULT gen_random_uuid(), post_id uuid, content text)",
            ],
        )
        .await;
        check(&db).await;
    }
}

// ---------------------------------------------------------------- numbers

#[model(table_name = "cw_numbers")]
pub struct Number {
    pub id: Id<Number>,
    pub single: f32,
    pub double: f64,
}

const NUM_SQLITE: &str = "CREATE TABLE cw_numbers (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     single REAL NOT NULL, double REAL NOT NULL)";
const NUM_PG: [&str; 2] = [
    "DROP TABLE IF EXISTS cw_numbers CASCADE",
    "CREATE TABLE cw_numbers (id bigserial PRIMARY KEY, single real NOT NULL, \
     double double precision NOT NULL)",
];

/// Rails `test_reassigning_infinity_does_not_mark_record_as_changed`: after a reload,
/// assigning the same +/-infinity leaves the record unchanged; a finite value is a change.
#[tokio::test]
async fn reassigning_infinity() {
    let _turn = PG_LOCK.lock().await;
    async fn check(db: &Db) {
        let rec = Number::new()
            .set(Number::single, f32::INFINITY)
            .set(Number::double, f64::NEG_INFINITY)
            .create()
            .on(db)
            .await
            .unwrap();
        let rec = Number::find(rec.id).on(db).await.unwrap();
        assert_eq!(rec.single, f32::INFINITY);
        assert_eq!(rec.double, f64::NEG_INFINITY);
        let same = rec
            .clone()
            .change()
            .set(Number::single, f32::INFINITY)
            .set(Number::double, f64::NEG_INFINITY);
        assert!(!same.has_changes_to_save());
        // Control: it does see a real change.
        assert!(rec.change().set(Number::single, 1.0).has_changes_to_save());
    }
    let db = sqlite().await;
    ddl(&db, &[NUM_SQLITE]).await;
    check(&db).await;
    if let Some(db) = pg().await {
        ddl(&db, &NUM_PG).await;
        check(&db).await;
    }
}

/// Rails `test_reassigning_nan_does_not_mark_record_as_changed`: NaN != NaN as an IEEE
/// value, yet reassigning NaN to a reloaded record is no change.
#[tokio::test]
async fn reassigning_nan_not_marked_changed() {
    let _turn = PG_LOCK.lock().await;
    async fn check(db: &Db) {
        let rec = Number::new()
            .set(Number::single, f32::NAN)
            .set(Number::double, f64::NAN)
            .create()
            .on(db)
            .await
            .unwrap();
        let rec = Number::find(rec.id).on(db).await.unwrap();
        assert!(rec.single.is_nan() && rec.double.is_nan());
        let same = rec
            .clone()
            .change()
            .set(Number::single, f32::NAN)
            .set(Number::double, f64::NAN);
        assert!(!same.has_changes_to_save());
        assert!(rec.change().set(Number::double, 1.0).has_changes_to_save());
    }
    // SQLite has no NaN (it stores NaN as NULL, which `NOT NULL` refuses), so the
    // load-then-reassign premise exists on PostgreSQL only.
    if let Some(db) = pg().await {
        ddl(&db, &NUM_PG).await;
        check(&db).await;
    }
}
