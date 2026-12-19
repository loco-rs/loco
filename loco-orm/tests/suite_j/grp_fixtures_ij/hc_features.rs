//! Unit HC (D223): what HB left. Nested attributes over a `has_and_belongs_to_many`, and the
//! framework items that follow it. SQL snapshots for SQLite and Postgres; behaviour on SQLite
//! always and Postgres when `ORM_PG_URL` is set. `docs/guide/querying.md` §122 is
//! `guide_*`.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{
    aggregate_of, foreign_key_of, foreign_type_of, AggregateInfo, Composed, Graph, NestedMany,
    RelColumn, RelationInfo,
};

// ---- nested attributes over a habtm ----------------------------------------------------------------

#[model(table_name = "hcf_crews", params)]
#[has_and_belongs_to_many(members: Member, join_table = "hcf_crews_members", nested(allow_destroy, limit = 2))]
#[has_and_belongs_to_many(rookies: Member, join_table = "hcf_crews_members", nested,
    scope = |q| q.filter(Member::rank.eq("rookie")))]
pub struct Crew {
    pub id: Id<Crew>,
    pub name: String,
}

#[model(table_name = "hcf_members", params)]
#[has_and_belongs_to_many(crews: Crew, join_table = "hcf_crews_members")]
pub struct Member {
    pub id: Id<Member>,
    #[validate(presence)]
    pub name: Option<String>,
    pub rank: Option<String>,
}

// ---- set_ids in the update's transaction ------------------------------------------------------------

#[model(table_name = "hcf_authors")]
#[has_many(posts: HcPost, foreign_key = author_id)]
pub struct HcAuthor {
    pub id: Id<HcAuthor>,
    #[validate(presence)]
    pub name: Option<String>,
}

#[model(table_name = "hcf_posts")]
pub struct HcPost {
    pub id: Id<HcPost>,
    pub author_id: Option<Id<HcAuthor>>,
    pub title: String,
}

// ---- foreign_type / foreign_key on a morph_to and its `as` -------------------------------------------

#[model(table_name = "hcf_images")]
pub struct Image {
    pub id: Id<Image>,
    #[polymorphic(Doc, foreign_type = imageable_class, foreign_key = imageable_identifier)]
    pub imageable: Imageable,
}

#[model(table_name = "hcf_docs")]
#[has_many(images: Image, as = imageable, foreign_type = imageable_class, foreign_key = imageable_identifier)]
pub struct Doc {
    pub id: Id<Doc>,
    pub title: String,
}

// ---- composed_of, counter_cache(active = false), a keyless target ------------------------------------

#[model(table_name = "hcf_places")]
pub struct Place {
    pub id: Id<Place>,
    pub street: Option<String>,
    pub city: Option<String>,
    #[column(default)]
    pub visits_count: i32,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Address {
    pub street: String,
    pub city: String,
}

impl Composed<Place> for Address {
    fn matches(&self) -> Cond<Place> {
        Cond::all_of([
            Place::street.eq(self.street.clone()),
            Place::city.eq(self.city.clone()),
        ])
    }
    fn blank() -> Cond<Place> {
        Cond::all_of([Place::street.is_null(), Place::city.is_null()])
    }
    fn compose(row: &Place) -> Option<Self> {
        Some(Self {
            street: row.street.clone()?,
            city: row.city.clone()?,
        })
    }
    fn aggregate() -> AggregateInfo {
        AggregateInfo::new::<Place, Self>("address")
            .map(Place::street, "street")
            .map(Place::city, "city")
            .allow_nil()
    }
}

#[model(table_name = "hcf_places")]
#[has_many(visits: Visit, foreign_key = place_id, counter_cache(active = false))]
#[has_many(counted_visits: Visit, foreign_key = place_id, counter_cache(column = visits_count))]
#[has_many(plain_visits: Visit, foreign_key = place_id)]
pub struct CountedPlace {
    pub id: Id<CountedPlace>,
    #[column(default)]
    pub visits_count: i32,
}

#[model(table_name = "hcf_visits")]
#[belongs_to(place: CountedPlace)]
pub struct Visit {
    pub id: Id<Visit>,
    pub place_id: Option<Id<CountedPlace>>,
}

/// A join row with no key of its own.
#[model(table_name = "hcf_links", primary_key = none)]
#[belongs_to(place: Place, foreign_key = place_id)]
pub struct Link {
    pub place_id: Id<Place>,
    pub other_id: i64,
}

#[model(table_name = "hcf_places")]
#[has_many(links: Link, foreign_key = place_id)]
pub struct LinkedPlace {
    pub id: Id<LinkedPlace>,
}

const SQLITE_DDL: [&str; 8] = [
    "CREATE TABLE hcf_crews (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE hcf_members (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT, rank TEXT)",
    "CREATE TABLE hcf_crews_members (crew_id INTEGER NOT NULL, member_id INTEGER NOT NULL)",
    "CREATE TABLE hcf_authors (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT)",
    "CREATE TABLE hcf_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, author_id INTEGER, title TEXT NOT NULL)",
    "CREATE TABLE hcf_docs (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL)",
    "CREATE TABLE hcf_images (id INTEGER PRIMARY KEY AUTOINCREMENT, imageable_class TEXT NOT NULL, imageable_identifier INTEGER NOT NULL)",
    "CREATE TABLE hcf_places (id INTEGER PRIMARY KEY AUTOINCREMENT, street TEXT, city TEXT, visits_count INTEGER NOT NULL DEFAULT 0)",
];

const POSTGRES_DDL: [&str; 16] = [
    "DROP TABLE IF EXISTS hcf_crews_members",
    "DROP TABLE IF EXISTS hcf_members",
    "DROP TABLE IF EXISTS hcf_crews",
    "DROP TABLE IF EXISTS hcf_posts",
    "DROP TABLE IF EXISTS hcf_authors",
    "DROP TABLE IF EXISTS hcf_images",
    "DROP TABLE IF EXISTS hcf_docs",
    "DROP TABLE IF EXISTS hcf_places",
    "CREATE TABLE hcf_crews (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE hcf_members (id bigserial PRIMARY KEY, name text, rank text)",
    "CREATE TABLE hcf_crews_members (crew_id bigint NOT NULL, member_id bigint NOT NULL)",
    "CREATE TABLE hcf_authors (id bigserial PRIMARY KEY, name text)",
    "CREATE TABLE hcf_posts (id bigserial PRIMARY KEY, author_id bigint, title text NOT NULL)",
    "CREATE TABLE hcf_docs (id bigserial PRIMARY KEY, title text NOT NULL)",
    "CREATE TABLE hcf_images (id bigserial PRIMARY KEY, imageable_class text NOT NULL, imageable_identifier bigint NOT NULL)",
    "CREATE TABLE hcf_places (id bigserial PRIMARY KEY, street text, city text, visits_count integer NOT NULL DEFAULT 0)",
];

#[derive(Clone, Default)]
struct Seen(Arc<Mutex<Vec<String>>>);

impl Seen {
    fn on(db: &Db) -> Self {
        let seen = Self::default();
        let sink = seen.0.clone();
        db.on_statement(move |event| sink.lock().unwrap().push(event.sql().to_owned()));
        seen
    }

    fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
}

/// Statements with the placeholder style and `RETURNING` folded, transaction control dropped.
fn plain(statements: Vec<String>) -> Vec<String> {
    statements
        .into_iter()
        .map(|s| {
            let mut out = String::new();
            let mut chars = s.chars().peekable();
            while let Some(c) = chars.next() {
                if c == '$' && chars.peek().is_some_and(char::is_ascii_digit) {
                    while chars.peek().is_some_and(char::is_ascii_digit) {
                        chars.next();
                    }
                    out.push('?');
                } else {
                    out.push(c);
                }
            }
            out.split(" RETURNING ").next().unwrap().to_owned()
        })
        .filter(|s| {
            !s.starts_with("BEGIN")
                && !s.starts_with("COMMIT")
                && !s.starts_with("ROLLBACK")
                && !s.starts_with("SAVEPOINT")
                && !s.starts_with("RELEASE")
        })
        .collect()
}

/// `crew.update(members_attributes: [{name: "Ann"}, {id: 3, name: "Bo"}, {id: 4, _destroy: "1"}])`:
/// what a Loco controller does with a JSON body.
async fn guide_nested_habtm(db: &Db, crew: &Crew, body: &str) -> Result<Crew> {
    #[derive(serde::Deserialize)]
    struct Form {
        members: NestedMany<MemberParams>,
    }
    let form: Form = serde_json::from_str(body).expect("params");
    Graph::of(crew)
        .nested(Crew::members, form.members)
        .save()
        .on(db)
        .await
}

async fn names(db: &Db, crew: &Crew) -> Result<Vec<String>> {
    Ok(crew
        .related(Crew::members)
        .order(Member::id)
        .all()
        .on(db)
        .await?
        .into_iter()
        .map(|m| m.name.unwrap())
        .collect())
}

async fn nested_habtm(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let seen = Seen::on(db);
    let crew = Crew::new().set(Crew::name, "Deck").create().on(db).await?;

    // New records: the target row, then its join row.
    seen.take();
    guide_nested_habtm(
        db,
        &crew,
        r#"{"members": {"0": {"name": "Ann"}, "1": {"name": "Bo"}}}"#,
    )
    .await?;
    assert_eq!(
        plain(seen.take()),
        [
            r#"INSERT INTO "hcf_members" ("name") VALUES (?)"#,
            r#"INSERT INTO "hcf_crews_members" ("crew_id", "member_id") VALUES (?, ?)"#,
            r#"INSERT INTO "hcf_members" ("name") VALUES (?)"#,
            r#"INSERT INTO "hcf_crews_members" ("crew_id", "member_id") VALUES (?, ?)"#,
        ]
    );
    assert_eq!(names(db, &crew).await?, ["Ann", "Bo"]);

    // An id updates that member among the crew's own; `_destroy` removes the join row only.
    let linked = crew
        .related(Crew::members)
        .order(Member::id)
        .all()
        .on(db)
        .await?;
    let body = format!(
        r#"{{"members": [{{"id": {}, "name": "Anna"}}, {{"id": "{}", "_destroy": "1"}}]}}"#,
        linked[0].id.get(),
        linked[1].id.get()
    );
    seen.take();
    guide_nested_habtm(db, &crew, &body).await?;
    let statements = plain(seen.take());
    assert_eq!(statements.len(), 3, "{statements:?}");
    assert!(statements[0].starts_with("SELECT") && statements[0].contains("hcf_crews_members"));
    assert_eq!(
        statements[1],
        r#"DELETE FROM "hcf_crews_members" WHERE "hcf_crews_members"."crew_id" = ? AND "hcf_crews_members"."member_id" IN (?)"#
    );
    assert_eq!(
        statements[2],
        r#"UPDATE "hcf_members" SET "name" = ? WHERE "hcf_members"."id" = ?"#
    );
    assert_eq!(names(db, &crew).await?, ["Anna"]);
    // The destroyed member is unlinked, not deleted.
    assert_eq!(Member::query().count().on(db).await?, 2);

    // A member linked to another crew is not this crew's: a typed error, nothing written.
    let other = Crew::new()
        .set(Crew::name, "Galley")
        .create()
        .on(db)
        .await?;
    let stranger = other
        .assoc(Crew::members)
        .create(Member::new().set(Member::name, "Cy"))
        .on(db)
        .await?;
    let missing = Graph::of(&crew)
        .nested(
            Crew::members,
            MemberParams::new().id(stranger.id).name("Stolen"),
        )
        .save()
        .on(db)
        .await;
    assert!(matches!(missing, Err(Error::NestedNotFound { .. })));
    assert_eq!(
        Member::find(stranger.id).on(db).await?.name.as_deref(),
        Some("Cy")
    );

    // `limit = 2`: three entries are refused before anything is written.
    let before = Member::query().count().on(db).await?;
    let three = Graph::of(&crew)
        .nested(
            Crew::members,
            NestedMany(vec![
                MemberParams::new().name("a"),
                MemberParams::new().name("b"),
                MemberParams::new().name("c"),
            ]),
        )
        .save()
        .on(db)
        .await;
    assert!(matches!(
        three,
        Err(Error::TooManyRecords {
            limit: 2,
            given: 3,
            ..
        })
    ));
    assert_eq!(Member::query().count().on(db).await?, before);

    // The relation's scope (`where(rank: "rookie")`) is applied to the record a nested entry
    // builds, as `association.scope.scope_for_create` does in Rails.
    Graph::of(&crew)
        .nested(
            Crew::rookies,
            NestedMany(vec![MemberParams::new().name("Dee")]),
        )
        .save()
        .on(db)
        .await?;
    let dee = Member::query()
        .filter(Member::name.eq("Dee"))
        .first()
        .on(db)
        .await?
        .expect("the nested entry was created");
    assert_eq!(dee.rank.as_deref(), Some("rookie"));
    assert_eq!(crew.related(Crew::rookies).count().on(db).await?, 1);
    Ok(())
}

async fn post_count(author: &HcAuthor, db: &Db) -> Result<i64> {
    author.related(HcAuthor::posts).count().on(db).await
}

/// `author.update(name: nil, post_ids: [])`, `author.update(name: "Dave", post_ids: [..])`.
async fn guide_set_ids(db: &Db) -> Result<()> {
    let seen = Seen::on(db);
    let david = HcAuthor::new()
        .set(HcAuthor::name, "David")
        .create()
        .on(db)
        .await?;
    let mut posts = Vec::new();
    for title in ["Welcome", "So I was thinking"] {
        posts.push(
            david
                .assoc(HcAuthor::posts)
                .create(HcPost::new().set(HcPost::title, title))
                .on(db)
                .await?,
        );
    }

    // The update fails its own validation: the collection is not touched.
    let refused = Graph::update(david.clone().change().set(HcAuthor::name, None::<String>))
        .set_ids(HcAuthor::posts, Vec::<Id<HcPost>>::new())
        .save()
        .on(db)
        .await;
    assert!(matches!(refused, Err(Error::Validation(_))));
    assert_eq!(post_count(&david, db).await?, 2);

    // A key with no row fails the collection after the row was written: both are undone.
    let unknown = Graph::update(david.clone().change().set(HcAuthor::name, "Dave"))
        .set_ids(HcAuthor::posts, [posts[0].id, Id::new(9_999)])
        .save()
        .on(db)
        .await;
    assert!(matches!(unknown, Err(Error::NotFound { .. })));
    assert_eq!(
        HcAuthor::find(david.id).on(db).await?.name.as_deref(),
        Some("David")
    );
    assert_eq!(post_count(&david, db).await?, 2);

    // Both land together.
    seen.take();
    let saved = Graph::update(david.clone().change().set(HcAuthor::name, "Dave"))
        .set_ids(HcAuthor::posts, [posts[0].id])
        .save()
        .on(db)
        .await?;
    assert_eq!(saved.name.as_deref(), Some("Dave"));
    assert_eq!(post_count(&david, db).await?, 1);
    let statements = plain(seen.take());
    assert_eq!(statements.len(), 5, "{statements:#?}");
    assert_eq!(
        statements[0],
        r#"UPDATE "hcf_authors" SET "name" = ? WHERE "hcf_authors"."id" = ?"#
    );
    assert!(statements[1].contains(r#"WHERE "hcf_posts"."id" IN (?)"#));
    assert!(statements[2].contains(r#"WHERE "hcf_posts"."author_id" = ?"#));
    assert_eq!(
        statements[3],
        r#"UPDATE "hcf_posts" SET "author_id" = ? WHERE "hcf_posts"."id" = ?"#
    );
    Ok(())
}

/// `has_many :images, as: :imageable, foreign_key: :imageable_identifier, foreign_type: :imageable_class`.
async fn guide_foreign_type(db: &Db) -> Result<()> {
    assert_eq!(foreign_type_of(Image::imageable).name(), "imageable_class");
    assert_eq!(
        foreign_key_of(Image::imageable).name(),
        "imageable_identifier"
    );
    let info = RelationInfo::describe(Doc::images);
    assert_eq!(
        info.type_column.map(RelColumn::name),
        Some("imageable_class")
    );
    assert_eq!(
        info.foreign_key.map(RelColumn::name),
        Some("imageable_identifier")
    );
    let seen = Seen::on(db);
    let doc = Doc::new().set(Doc::title, "Spec").create().on(db).await?;
    seen.take();
    let image = doc.assoc(Doc::images).create(Image::new()).on(db).await?;
    assert_eq!(
        plain(seen.take()),
        [r#"INSERT INTO "hcf_images" ("imageable_class", "imageable_identifier") VALUES (?, ?)"#]
    );
    let reached = doc.related(Doc::images).all().on(db).await?;
    assert_eq!(reached.len(), 1);
    assert_eq!(reached[0].id, image.id);
    let sql = doc.related(Doc::images).to_sql(db.dialect())?;
    assert!(
        sql.contains(r#""hcf_images"."imageable_class" = "#) || sql.contains("imageable_class"),
        "{sql}"
    );
    Ok(())
}

#[test]
fn aggregates_and_counter_caches_and_keyless_targets_are_reflected() {
    // `reflect_on_aggregation(:address)`
    let address = aggregate_of::<Place, Address>();
    assert_eq!(address.name, "address");
    assert_eq!(address.class, "Address");
    assert_eq!(address.model, "Place");
    assert!(address.allow_nil);
    assert_eq!(
        address
            .mapping
            .iter()
            .map(|(column, attribute)| (column.name(), *attribute))
            .collect::<Vec<_>>(),
        [("street", "street"), ("city", "city")]
    );

    // `counter_cache: { active: false }` names the column and does not use it.
    let inactive = RelationInfo::describe(CountedPlace::visits);
    assert_eq!(
        inactive.counter_cache.map(RelColumn::name),
        Some("visits_count")
    );
    assert!(!inactive.counter_cache_active);
    let counted = RelationInfo::describe(CountedPlace::counted_visits);
    assert_eq!(
        counted.counter_cache.map(RelColumn::name),
        Some("visits_count")
    );
    assert!(counted.counter_cache_active);
    assert_eq!(
        RelationInfo::describe(CountedPlace::plain_visits).counter_cache,
        None
    );

    // A primary key asked of a model without one raises.
    let links = RelationInfo::describe(LinkedPlace::links);
    assert!(matches!(
        links.try_association_primary_key(),
        Err(Error::UnknownPrimaryKey {
            model: "Link",
            table: "hcf_links"
        })
    ));
    assert!(matches!(
        RelationInfo::describe(Link::place).try_active_record_primary_key(),
        Err(Error::UnknownPrimaryKey { model: "Link", .. })
    ));
    assert_eq!(
        RelationInfo::describe(LinkedPlace::links)
            .try_active_record_primary_key()
            .map(RelColumn::name)
            .unwrap(),
        "id"
    );
    assert_eq!(
        Error::UnknownPrimaryKey {
            model: "Link",
            table: "hcf_links"
        }
        .to_string(),
        "Unknown primary key for table hcf_links in model Link."
    );
}

#[tokio::test]
async fn sqlite_then_postgres() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    nested_habtm(&db, &SQLITE_DDL).await?;
    guide_set_ids(&db).await?;
    guide_foreign_type(&db).await?;
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("hc_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    nested_habtm(&db, &POSTGRES_DDL).await?;
    guide_set_ids(&db).await?;
    guide_foreign_type(&db).await?;
    for statement in &POSTGRES_DDL[..8] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
