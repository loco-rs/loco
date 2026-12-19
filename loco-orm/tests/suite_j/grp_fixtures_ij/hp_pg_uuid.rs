//! Rails `adapters/postgresql/uuid_test.rb`, the `deferred(oracle-trace)` rows (D1169). One
//! function per manifest id; the oracle has no trace for them yet, so none is flipped (D960).
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    non_snake_case
)]

use loco_orm::migrate::reflect::DbColumnType;
use loco_orm::migrate::{Migrations, Migrator};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::types::{Attr, AttributeInput, UuidAttr};

use super::common;
use common::UpOnly;

type Guid = Attr<UuidAttr>;

fn guid(input: impl Into<AttributeInput>) -> Option<Guid> {
    Guid::cast(input).unwrap()
}

#[model(table_name = "uuid_data_type")]
pub struct UuidType {
    pub id: Id<UuidType>,
    pub guid: Option<Guid>,
}

#[model(table_name = "pg_uuids")]
pub struct PgUuid {
    #[primary_key]
    #[column(default)]
    pub id: Uuid,
    pub name: Option<String>,
    #[column(default)]
    pub other_uuid: Option<Uuid>,
}

#[model(table_name = "pg_uuid_forums")]
#[has_many(posts: UuidPost, foreign_key = uuid_forum_id)]
#[has_many(comments: UuidComment, through = posts, source = comments)]
pub struct UuidForum {
    #[primary_key]
    #[column(default)]
    pub id: Uuid,
    pub name: Option<String>,
}

#[model(table_name = "pg_uuid_posts")]
#[belongs_to(forum: UuidForum, foreign_key = uuid_forum_id)]
#[has_many(comments: UuidComment, foreign_key = uuid_post_id)]
pub struct UuidPost {
    #[primary_key]
    #[column(default)]
    pub id: Uuid,
    pub uuid_forum_id: Option<Uuid>,
    pub title: Option<String>,
}

#[model(table_name = "pg_uuid_comments")]
#[belongs_to(post: UuidPost, foreign_key = uuid_post_id)]
pub struct UuidComment {
    #[primary_key]
    #[column(default)]
    pub id: Uuid,
    pub uuid_post_id: Option<Uuid>,
    pub content: Option<String>,
}

const CANON: &str = "a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11";

async fn uuid_data_type(name: &str) -> Option<Db> {
    let db = common::pg(name).await?;
    Migrator::new(
        &db,
        Migrations::new().add(
            1,
            "m",
            UpOnly(|s| {
                s.create_table("uuid_data_type", |t| {
                    t.id();
                    t.uuid("guid").null();
                });
            }),
        ),
    )
    .up()
    .await
    .unwrap();
    Some(db)
}

async fn uuid_tables(name: &str) -> Option<Db> {
    let db = common::pg(name).await?;
    Migrator::new(
        &db,
        Migrations::new().add(
            1,
            "m",
            UpOnly(|s| {
                s.create_table("pg_uuid_forums", |t| {
                    t.uuid_id().default_sql("gen_random_uuid()");
                    t.string("name").null();
                });
                s.create_table("pg_uuid_posts", |t| {
                    t.uuid_id().default_sql("gen_random_uuid()");
                    t.uuid("uuid_forum_id").null();
                    t.string("title").null();
                });
                s.create_table("pg_uuid_comments", |t| {
                    t.uuid_id().default_sql("gen_random_uuid()");
                    t.uuid("uuid_post_id").null();
                    t.string("content").null();
                });
                s.create_table("pg_uuids", |t| {
                    t.uuid_id().default_sql("gen_random_uuid()");
                    t.string("name").null();
                    t.uuid("other_uuid").default_sql("gen_random_uuid()");
                });
            }),
        ),
    )
    .up()
    .await
    .unwrap();
    Some(db)
}

#[tokio::test]
async fn adapters__postgresql__uuid__test_data_type_of_uuid_types() {
    let Some(db) = uuid_data_type("hp_uu1").await else {
        return;
    };
    let cols = db.schema().columns("uuid_data_type").await.unwrap();
    let c = cols.iter().find(|c| c.name == "guid").unwrap();
    assert_eq!(c.ty, DbColumnType::Guid);
    assert_eq!(c.sql_type, "uuid");
    assert!(!c.array);
    // not a binary type: the cast takes text, and the value is a `Uuid`
    assert_eq!(guid(CANON).unwrap().0, Uuid::parse_str(CANON).unwrap());
}

#[tokio::test]
async fn adapters__postgresql__uuid__test_treat_blank_uuid_as_nil() {
    let Some(db) = uuid_data_type("hp_uu2").await else {
        return;
    };
    UuidType::new()
        .set(UuidType::guid, guid(""))
        .create()
        .on(&db)
        .await
        .unwrap();
    let last = UuidType::query().first().on(&db).await.unwrap().unwrap();
    assert!(last.guid.is_none());
}

#[tokio::test]
async fn adapters__postgresql__uuid__test_treat_invalid_uuid_as_nil() {
    let Some(db) = uuid_data_type("hp_uu3").await else {
        return;
    };
    let rec = UuidType::new()
        .set(UuidType::guid, guid("foobar"))
        .create()
        .on(&db)
        .await
        .unwrap();
    assert!(rec.guid.is_none());
}

#[tokio::test]
async fn adapters__postgresql__uuid__test_invalid_uuid_dont_modify_before_type_cast() {
    // The cast never consumes the raw input: what was assigned is still the caller's string,
    // and the cast of it is nil.
    let raw_input = String::from("foobar");
    let input = AttributeInput::from(raw_input.as_str());
    assert!(matches!(&input, AttributeInput::Text(t) if t == "foobar"));
    assert!(Guid::cast(input).unwrap().is_none());
    assert_eq!(raw_input, "foobar");
}

#[tokio::test]
async fn adapters__postgresql__uuid__test_invalid_uuid_dont_match_to_nil() {
    let Some(db) = uuid_data_type("hp_uu5").await else {
        return;
    };
    UuidType::new().create().on(&db).await.unwrap();
    // "" and "foobar" cast to nil, so there is no uuid to compare with: no row matches
    // either as a value, while the nil row is still the only one that is null.
    assert!(guid("").is_none() && guid("foobar").is_none());
    let none_of = UuidType::filter(UuidType::guid.eq(guid(CANON).unwrap()));
    assert_eq!(none_of.count().on(&db).await.unwrap(), 0);
    assert_eq!(
        UuidType::filter(UuidType::guid.is_null())
            .count()
            .on(&db)
            .await
            .unwrap(),
        1
    );
}

#[tokio::test]
async fn adapters__postgresql__uuid__test_uuid_change_format_does_not_mark_dirty() {
    let Some(db) = uuid_data_type("hp_uu6").await else {
        return;
    };
    let text = "abcd-0123-4567-89ef-dead-beef-0101-1010";
    let model = UuidType::new()
        .set(UuidType::guid, guid(text))
        .create()
        .on(&db)
        .await
        .unwrap();
    let swapped: String = text
        .chars()
        .map(|c| {
            if c.is_ascii_lowercase() {
                c.to_ascii_uppercase()
            } else {
                c.to_ascii_lowercase()
            }
        })
        .collect();
    assert!(!model
        .clone()
        .change()
        .set(UuidType::guid, guid(swapped.as_str()))
        .has_changes_to_save());
    assert!(!model
        .clone()
        .change()
        .set(UuidType::guid, guid(format!("{{{swapped}}}")))
        .has_changes_to_save());
}

#[tokio::test]
async fn adapters__postgresql__uuid__test_acceptable_uuid_regex() {
    for valid in [
        "A0EEBC99-9C0B-4EF8-BB6D-6BB9BD380A11",
        "{a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11}",
        "a0eebc999c0b4ef8bb6d6bb9bd380a11",
        "a0ee-bc99-9c0b-4ef8-bb6d-6bb9-bd38-0a11",
        "{a0eebc99-9c0b4ef8-bb6d6bb9-bd380a11}",
        // not RFC 4122 ("f" variant) but PostgreSQL takes it, so it is not blocked
        "{a0eebc99-9c0b-4ef8-fb6d-6bb9bd380a11}",
    ] {
        assert!(guid(valid).is_some(), "{valid}");
    }
    let invalid: Vec<AttributeInput> = vec![
        AttributeInput::Json(serde_json::json!(["A0EEBC99-9C0B-4EF8-BB6D-6BB9BD380A11"])),
        AttributeInput::Json(serde_json::json!({})),
        0i64.into(),
        0.0f64.into(),
        true.into(),
        "Z0000C99-9C0B-4EF8-BB6D-6BB9BD380A11".into(),
        "a0eebc999r0b4ef8ab6d6bb9bd380a11".into(),
        "a0ee-bc99------4ef8-bb6d-6bb9-bd38-0a11".into(),
        "{a0eebc99-bb6d6bb9-bd380a11}".into(),
        "{a0eebc99-9c0b4ef8-bb6d6bb9-bd380a11".into(),
        "a0eebc99-9c0b4ef8-bb6d6bb9-bd380a11}".into(),
    ];
    for bad in invalid {
        assert!(Guid::cast(bad.clone()).unwrap().is_none(), "{bad:?}");
    }
}

#[tokio::test]
async fn adapters__postgresql__uuid__test_uuid_formats() {
    let Some(db) = uuid_data_type("hp_uu8").await else {
        return;
    };
    for valid in [
        "A0EEBC99-9C0B-4EF8-BB6D-6BB9BD380A11",
        "{a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11}",
        "a0eebc999c0b4ef8bb6d6bb9bd380a11",
        "a0ee-bc99-9c0b-4ef8-bb6d-6bb9-bd38-0a11",
        "{a0eebc99-9c0b4ef8-bb6d6bb9-bd380a11}",
    ] {
        UuidType::new()
            .set(UuidType::guid, guid(valid))
            .create()
            .on(&db)
            .await
            .unwrap();
        let last = UuidType::query()
            .order(UuidType::id.desc())
            .first()
            .on(&db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(last.guid.unwrap().0.to_string(), CANON);
    }
}

#[tokio::test]
async fn adapters__postgresql__uuid__test_uniqueness_validation_ignores_uuid() {
    let Some(db) = uuid_data_type("hp_uu9").await else {
        return;
    };
    let record = UuidType::new()
        .set(
            UuidType::guid,
            guid("a0ee-bc99-9c0b-4ef8-bb6d-6bb9-bd38-0a11"),
        )
        .create()
        .on(&db)
        .await
        .unwrap();
    let value = record.guid.clone().unwrap();
    assert_eq!(value.0.to_string(), CANON);
    // the same value in another spelling is the duplicate a uniqueness check finds
    let dup = guid("A0EEBC99-9C0B-4EF8-BB6D-6BB9BD380A11").unwrap();
    assert_eq!(dup, value);
    let taken = UuidType::filter(UuidType::guid.eq(dup))
        .exists()
        .on(&db)
        .await
        .unwrap();
    assert!(taken);
}

#[tokio::test]
async fn adapters__postgresql__uuid__test_id_is_uuid() {
    let Some(db) = uuid_tables("hp_uu10").await else {
        return;
    };
    let cols = db.schema().columns("pg_uuids").await.unwrap();
    let id = cols.iter().find(|c| c.name == "id").unwrap();
    assert_eq!(id.ty, DbColumnType::Guid);
    assert!(PgUuid::query().first().on(&db).await.unwrap().is_none());
}

#[tokio::test]
async fn adapters__postgresql__uuid__test_id_has_a_default() {
    let Some(db) = uuid_tables("hp_uu11").await else {
        return;
    };
    let u = PgUuid::new().create().on(&db).await.unwrap();
    assert_ne!(u.id, Uuid::nil());
}

#[tokio::test]
async fn adapters__postgresql__uuid__test_auto_create_uuid() {
    let Some(db) = uuid_tables("hp_uu12").await else {
        return;
    };
    let u = PgUuid::new().create().on(&db).await.unwrap();
    let u = PgUuid::find(u.id).on(&db).await.unwrap();
    assert!(u.other_uuid.is_some());
}

#[tokio::test]
async fn adapters__postgresql__uuid__test_id_allows_default_override_via_nil() {
    let Some(db) = common::pg("hp_uu13").await else {
        return;
    };
    Migrator::new(
        &db,
        Migrations::new().add(
            1,
            "m",
            UpOnly(|s| {
                s.create_table("pg_uuids", |t| {
                    t.uuid_id();
                    t.string("name").null();
                });
            }),
        ),
    )
    .up()
    .await
    .unwrap();
    let default: (Option<String>,) = raw::query(
        "SELECT pg_get_expr(d.adbin, d.adrelid) FROM pg_attribute a \
         LEFT OUTER JOIN pg_attrdef d ON a.attrelid = d.adrelid AND a.attnum = d.adnum \
         WHERE a.attname = 'id' AND a.attrelid = 'pg_uuids'::regclass",
    )
    .one()
    .on(&db)
    .await
    .unwrap();
    assert_eq!(default.0, None);
}

#[tokio::test]
async fn adapters__postgresql__uuid__test_collection_association_with_uuid() {
    let Some(db) = uuid_tables("hp_uu14").await else {
        return;
    };
    let post = UuidPost::new().create().on(&db).await.unwrap();
    let comment = UuidComment::new()
        .set(UuidComment::uuid_post_id, post.id)
        .create()
        .on(&db)
        .await
        .unwrap();
    let found = post
        .related(UuidPost::comments)
        .filter(UuidComment::id.eq(comment.id))
        .first()
        .on(&db)
        .await
        .unwrap();
    assert!(found.is_some());
    assert_eq!(
        comment
            .related(UuidComment::post)
            .sole()
            .on(&db)
            .await
            .unwrap()
            .id,
        post.id
    );
}

#[tokio::test]
async fn adapters__postgresql__uuid__test_find_with_uuid() {
    let Some(db) = uuid_tables("hp_uu15").await else {
        return;
    };
    UuidPost::new().create().on(&db).await.unwrap();
    let missing = Uuid::from_u128(123_456);
    assert!(matches!(
        UuidPost::find(missing).on(&db).await,
        Err(Error::NotFound { .. })
    ));
}

#[tokio::test]
async fn adapters__postgresql__uuid__test_find_by_with_uuid() {
    let Some(db) = uuid_tables("hp_uu16").await else {
        return;
    };
    UuidPost::new().create().on(&db).await.unwrap();
    let missing = Uuid::from_u128(789);
    assert!(UuidPost::find_by(UuidPost::id.eq(missing))
        .on(&db)
        .await
        .unwrap()
        .is_none());
}

#[tokio::test]
async fn adapters__postgresql__uuid__test_uuid_primary_key_and_disable_joins_with_delegate_cache() {
    let Some(db) = uuid_tables("hp_uu17").await else {
        return;
    };
    let forum = UuidForum::new().create().on(&db).await.unwrap();
    let mut want = Vec::new();
    for count in [2, 3] {
        let post = UuidPost::new()
            .set(UuidPost::uuid_forum_id, forum.id)
            .create()
            .on(&db)
            .await
            .unwrap();
        for _ in 0..count {
            want.push(
                UuidComment::new()
                    .set(UuidComment::uuid_post_id, post.id)
                    .create()
                    .on(&db)
                    .await
                    .unwrap()
                    .id,
            );
        }
    }
    want.sort();
    let mut got = forum
        .related(UuidForum::comments)
        .order(UuidComment::id)
        .select(UuidComment::id)
        .all()
        .on(&db)
        .await
        .unwrap();
    got.sort();
    assert_eq!(got, want);
}
