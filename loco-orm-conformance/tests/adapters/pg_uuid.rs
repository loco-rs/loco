//! `adapters/postgresql/uuid_test.rb`, the rows that do not need a relation or schema dump
//! (D3009): the uuid cast of `UUIDType` (blank, invalid, formats), uniqueness, and the generated
//! primary key. Every row asserts against the PostgreSQL trace.
use loco_orm::attributes::{Attribute, AttributeSet, Typed};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::types::{Attr, AttributeInput, UuidAttr};
use loco_orm::NewRow;
use loco_orm_conformance::ar::rq::expect_eq;
use loco_orm_conformance::mig::{is_binary, Mig, Sym};
use loco_orm_conformance::oracle::check_err;
use loco_orm_conformance::oracle::{check_passes, check_random_set, rails_skipped};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::ser::Ser;

use std::sync::Arc;

type Guid = Attr<UuidAttr>;

fn guid(input: impl Into<AttributeInput>) -> Option<Guid> {
    Guid::cast(input).unwrap()
}

#[allow(
    clippy::ref_option,
    reason = "the helper is called with `&row.column` at every call site; `Option<&T>` would need `.as_ref()` at each"
)]
fn text_of(g: &Option<Guid>) -> Option<String> {
    g.as_ref().map(|g| g.0.to_string())
}

/// A Ruby class in the trace: `{"__class": name}`.
struct Class(&'static str);

impl Ser for Class {
    fn ser(&self) -> serde_json::Value {
        serde_json::json!({ "__class": self.0 })
    }
}

#[model(table_name = "uuid_data_type")]
pub struct UuidType {
    pub id: Id<UuidType>,
    pub guid: Option<Guid>,
}

/// `validates :guid, uniqueness: { case_sensitive: false }`.
#[model(table_name = "uuid_data_type")]
pub struct UniqueUuid {
    pub id: Id<UniqueUuid>,
    #[validate(uniqueness(case_insensitive))]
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

async fn uuid_data_type(cx: &Cx) {
    raw::execute("CREATE TABLE uuid_data_type (id bigserial PRIMARY KEY, guid uuid)")
        .run()
        .on(cx.db())
        .await
        .unwrap();
}

async fn pg_uuids(cx: &Cx) {
    raw::execute(
        "CREATE TABLE pg_uuids (id uuid PRIMARY KEY DEFAULT gen_random_uuid(), name varchar, \
         other_uuid uuid DEFAULT gen_random_uuid())",
    )
    .run()
    .on(cx.db())
    .await
    .unwrap();
}

const FORMATS: [&str; 5] = [
    "A0EEBC99-9C0B-4EF8-BB6D-6BB9BD380A11",
    "{a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11}",
    "a0eebc999c0b4ef8bb6d6bb9bd380a11",
    "a0ee-bc99-9c0b-4ef8-bb6d-6bb9-bd38-0a11",
    "{a0eebc99-9c0b4ef8-bb6d6bb9-bd380a11}",
];

#[tokio::test]
async fn adapters__postgresql__uuid__test_data_type_of_uuid_types() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    uuid_data_type(&cx).await;
    let cols = cx.db().schema().columns("uuid_data_type").await.unwrap();
    let c = cols.iter().find(|c| c.name == "guid").unwrap();
    let logical = if c.ty == loco_orm::migrate::reflect::DbColumnType::Guid {
        "uuid"
    } else {
        "other"
    };
    check("L95", &Sym::new(logical));
    check("L96", &c.sql_type);
    check("L97", &!c.array);
    check("L100", &!is_binary::<UuidType>("guid"));
}

#[tokio::test]
async fn adapters__postgresql__uuid__test_treat_blank_uuid_as_nil() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    uuid_data_type(&cx).await;
    UuidType::new()
        .set(UuidType::guid, guid(""))
        .create()
        .on(cx.db())
        .await
        .unwrap();
    let last = UuidType::query()
        .order(UuidType::id.desc())
        .first()
        .on(cx.db())
        .await
        .unwrap()
        .unwrap();
    check("L105", &text_of(&last.guid));
}

#[tokio::test]
async fn adapters__postgresql__uuid__test_treat_invalid_uuid_as_nil() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    uuid_data_type(&cx).await;
    let rec = UuidType::new()
        .set(UuidType::guid, guid("foobar"))
        .create()
        .on(cx.db())
        .await
        .unwrap();
    check("L110", &text_of(&rec.guid));
}

#[tokio::test]
async fn adapters__postgresql__uuid__test_invalid_uuid_dont_modify_before_type_cast() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::isolated(&[]).await;
    // `UUIDType.new guid: "foobar"`: the attribute's value is nil, and `guid_before_type_cast` is the text assigned.
    let mut record = AttributeSet::new();
    let ty = Arc::new(Typed::<UuidAttr>::new());
    record.insert(Attribute::from_user("guid", "foobar", ty));
    let guid = record.attribute("guid");
    let is_nil = *guid.value().unwrap() == AttributeInput::Nil;
    let AttributeInput::Text(text) = guid.value_before_type_cast() else {
        panic!("not the text assigned: {guid:?}");
    };
    check("L115", &is_nil.then_some(text));
}

#[tokio::test]
async fn adapters__postgresql__uuid__test_uuid_change_format_does_not_mark_dirty() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    uuid_data_type(&cx).await;
    let text = "abcd-0123-4567-89ef-dead-beef-0101-1010";
    let model = UuidType::new()
        .set(UuidType::guid, guid(text))
        .create()
        .on(cx.db())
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
    let first = model.change().set(UuidType::guid, guid(swapped.as_str()));
    check("L127", &!first.has_changes_to_save());
    let second = model
        .change()
        .set(UuidType::guid, guid(format!("{{{swapped}}}")));
    check("L130", &!second.has_changes_to_save());
}

#[tokio::test]
async fn adapters__postgresql__uuid__test_acceptable_uuid_regex() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::isolated(&[]).await;
    for valid in [
        "A0EEBC99-9C0B-4EF8-BB6D-6BB9BD380A11",
        "{a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11}",
        "a0eebc999c0b4ef8bb6d6bb9bd380a11",
        "a0ee-bc99-9c0b-4ef8-bb6d-6bb9-bd38-0a11",
        "{a0eebc99-9c0b4ef8-bb6d6bb9-bd380a11}",
        // not RFC 4122 ("f" variant) but PostgreSQL takes it, so it is not blocked
        "{a0eebc99-9c0b-4ef8-fb6d-6bb9bd380a11}",
        // the Rails `DuckUUID` answers `to_s`: loco-orm takes the text
        "A0EEBC99-9C0B-4EF8-BB6D-6BB9BD380A11",
    ] {
        let class = if guid(valid).is_some() {
            "String"
        } else {
            "NilClass"
        };
        check("L158", &Class(class));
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
        check("L174", &text_of(&Guid::cast(bad).unwrap()));
    }
}

#[tokio::test]
async fn adapters__postgresql__uuid__test_uuid_formats() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    uuid_data_type(&cx).await;
    for valid in FORMATS {
        UuidType::new()
            .set(UuidType::guid, guid(valid))
            .create()
            .on(cx.db())
            .await
            .unwrap();
        let last = UuidType::query()
            .order(UuidType::id.desc())
            .first()
            .on(cx.db())
            .await
            .unwrap()
            .unwrap();
        check("L186", &text_of(&last.guid));
    }
}

#[tokio::test]
async fn adapters__postgresql__uuid__test_uniqueness_validation_ignores_uuid() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    uuid_data_type(&cx).await;
    let record = UniqueUuid::new()
        .set(
            UniqueUuid::guid,
            guid("a0ee-bc99-9c0b-4ef8-bb6d-6bb9-bd38-0a11"),
        )
        .create()
        .on(cx.db())
        .await
        .unwrap();
    check("L208", &record.guid.is_some());
    // `duplicate_record.valid?` runs the validator's SELECT, whose LOWER() must leave a uuid alone.
    let (duplicate, sql) = capture(async {
        UniqueUuid::new()
            .set(UniqueUuid::guid, record.guid.clone())
            .validate_with()
            .on(cx.db())
            .await
    })
    .await;
    expect_eq("one uniqueness query", &sql.statements.len(), &1);
    let invalid = duplicate.is_err_and(|e| e.validation().is_some());
    check("L209", &invalid);
}

#[tokio::test]
async fn adapters__postgresql__uuid__test_id_is_uuid() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    pg_uuids(&cx).await;
    let cols = cx.db().schema().columns("pg_uuids").await.unwrap();
    let id = cols.iter().find(|c| c.name == "id").unwrap();
    let logical = if id.ty == loco_orm::migrate::reflect::DbColumnType::Guid {
        "uuid"
    } else {
        "other"
    };
    check("L254", &Sym::new(logical));
    check("L255", &if id.primary_key { "id" } else { "" });
}

#[tokio::test]
async fn adapters__postgresql__uuid__test_id_has_a_default() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    pg_uuids(&cx).await;
    let u = PgUuid::new().create().on(cx.db()).await.unwrap();
    check_random_set("L260", Some(&u.id.to_string()));
}

#[tokio::test]
async fn adapters__postgresql__uuid__test_auto_create_uuid() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    pg_uuids(&cx).await;
    let u = PgUuid::new().create().on(cx.db()).await.unwrap();
    let u = u.reload().on(cx.db()).await.unwrap();
    check_random_set("L266", u.other_uuid.map(|v| v.to_string()).as_deref());
}

#[tokio::test]
async fn adapters__postgresql__uuid__test_id_allows_default_override_via_nil() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    // `create_table("pg_uuids", id: :uuid, default: nil)`.
    m.apply(|s| {
        s.create_table("pg_uuids", |t| {
            t.uuid_id().no_default();
            t.string("name").null();
        });
    })
    .await
    .unwrap();
    let default: (Option<String>,) = raw::query(
        "SELECT pg_get_expr(d.adbin, d.adrelid) FROM pg_attribute a \
         LEFT OUTER JOIN pg_attrdef d ON a.attrelid = d.adrelid AND a.attnum = d.adnum \
         WHERE a.attname = 'id' AND a.attrelid = 'pg_uuids'::regclass",
    )
    .one()
    .on(m.db())
    .await
    .unwrap();
    check("L340", &default.0);
}

// ---- uuid-keyed models (PostgresqlUUIDTestInverseOf, PostgresqlUUIDTestDisableJoins) ------------

#[model(table_name = "pg_uuid_forums")]
#[has_many(posts: UForumPost)]
#[has_many(comments_without_joins: UForumComment, through = posts, source = comments, disable_joins)]
pub struct UForum {
    #[primary_key]
    #[column(default)]
    pub id: Uuid,
    pub name: Option<String>,
}

#[model(table_name = "pg_uuid_posts")]
#[belongs_to(forum: UForum, foreign_key = uuid_forum_id)]
#[has_many(comments: UForumComment, foreign_key = uuid_post_id)]
pub struct UForumPost {
    #[primary_key]
    #[column(default)]
    pub id: Uuid,
    pub uuid_forum_id: Option<Uuid>,
    pub title: Option<String>,
}

#[model(table_name = "pg_uuid_comments")]
#[belongs_to(post: UForumPost, foreign_key = uuid_post_id)]
pub struct UForumComment {
    #[primary_key]
    #[column(default)]
    pub id: Uuid,
    pub uuid_post_id: Option<Uuid>,
    pub content: Option<String>,
}

async fn uuid_posts_and_comments(cx: &Cx, forums: bool) {
    let mut ddl = vec![
        "CREATE TABLE pg_uuid_posts (id uuid PRIMARY KEY DEFAULT gen_random_uuid(), uuid_forum_id uuid, title varchar)",
        "CREATE TABLE pg_uuid_comments (id uuid PRIMARY KEY DEFAULT gen_random_uuid(), uuid_post_id uuid, content varchar)",
    ];
    if forums {
        ddl.push("CREATE TABLE pg_uuid_forums (id uuid PRIMARY KEY DEFAULT gen_random_uuid(), name varchar)");
    }
    for s in ddl {
        raw::execute(s).run().on(cx.db()).await.unwrap();
    }
}

#[tokio::test]
async fn adapters__postgresql__uuid__test_invalid_uuid_dont_match_to_nil() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    uuid_data_type(&cx).await;
    UuidType::new().create().on(cx.db()).await.unwrap();
    // "" and "foobar" cast to nil: Rails asks `guid = NULL`, which the row with a NULL guid does not satisfy. A typed
    for (line, input) in [("L120", ""), ("L121", "foobar")] {
        let matching = guid(input).map_or_else(
            || UuidType::guid.eq(loco_orm::sql::null::<Guid>()),
            |guid| UuidType::guid.eq(loco_orm::sql::val(guid).nullable()),
        );
        let matches = UuidType::filter(matching).all().on(cx.db()).await.unwrap();
        check_passes(line, matches.is_empty());
    }
}

#[tokio::test]
async fn adapters__postgresql__uuid__test_collection_association_with_uuid() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    uuid_posts_and_comments(&cx, false).await;
    let post = UForumPost::new().create().on(cx.db()).await.unwrap();
    let comment = post
        .assoc(UForumPost::comments)
        .create(UForumComment::new())
        .on(cx.db())
        .await
        .unwrap();
    let found = post
        .related(UForumPost::comments)
        .find(comment.id)
        .on(cx.db())
        .await;
    check_passes("L405", found.is_ok());
}

#[tokio::test]
async fn adapters__postgresql__uuid__test_find_with_uuid() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    uuid_posts_and_comments(&cx, false).await;
    UForumPost::new().create().on(cx.db()).await.unwrap();
    // `find(123456)`: the number is no uuid, so Rails asks for `id = NULL`.
    let key = guid(123_456).map_or_else(
        || UForumPost::id.eq(loco_orm::sql::null::<Uuid>()),
        |guid| UForumPost::id.eq(loco_orm::sql::val(guid.0).nullable()),
    );
    let found = UForumPost::filter(key).first_or_fail().on(cx.db()).await;
    check_err("L410", &found);
}

#[tokio::test]
async fn adapters__postgresql__uuid__test_find_by_with_uuid() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    uuid_posts_and_comments(&cx, false).await;
    UForumPost::new().create().on(cx.db()).await.unwrap();
    // `find_by(id: 789)`: the number is no uuid, so Rails asks for `id = NULL`.
    let key = guid(789).map_or_else(
        || UForumPost::id.eq(loco_orm::sql::null::<Uuid>()),
        |guid| UForumPost::id.eq(loco_orm::sql::val(guid.0).nullable()),
    );
    let found = UForumPost::filter(key).first().on(cx.db()).await.unwrap();
    check("L417", &found.map(|p| p.id.to_string()));
}

#[tokio::test]
async fn adapters__postgresql__uuid__test_uuid_primary_key_and_disable_joins_with_delegate_cache() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    uuid_posts_and_comments(&cx, true).await;
    let forum = UForum::new().create().on(cx.db()).await.unwrap();
    let mut expected = Vec::new();
    for n in [2, 3] {
        let post = UForumPost::new()
            .set(UForumPost::uuid_forum_id, forum.id)
            .create()
            .on(cx.db())
            .await
            .unwrap();
        for _ in 0..n {
            let c = UForumComment::new()
                .set(UForumComment::uuid_post_id, post.id)
                .create()
                .on(cx.db())
                .await
                .unwrap();
            expected.push(c.id);
        }
    }
    expected.sort();
    let got: Vec<Uuid> = forum
        .related(UForum::comments_without_joins)
        .order(UForumComment::id.asc())
        .all()
        .on(cx.db())
        .await
        .unwrap()
        .into_iter()
        .map(|c| c.id)
        .collect();
    check_passes("L476", got == expected);
}
