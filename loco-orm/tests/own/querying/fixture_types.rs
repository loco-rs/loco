//! What a fixture file writes as text goes into a PostgreSQL column of any type.
use loco_orm::fixtures::{identify, identify_uuid, FixtureFolder, Fixtures};
use loco_orm::prelude::*;
use loco_orm::raw;

use super::common::{dbs, pg};
use super::run;

/// The files of `folder`, each a table, loaded into `db`.
async fn load(db: &Db, name: &str, files: &[(&str, String)]) -> Result<usize> {
    let dir = std::env::temp_dir().join(format!("own_fixture_{name}_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (table, yaml) in files {
        std::fs::write(dir.join(format!("{table}.yml")), yaml).unwrap();
    }
    let folder = FixtureFolder::read(&dir);
    std::fs::remove_dir_all(&dir).unwrap();
    folder?.load().on(db).await
}

/// `@` is the schema the extension is in. `(column type, YAML, the text PostgreSQL shows)`.
const TYPES: [(&str, &str, &str); 39] = [
    ("ticket_priority", "high", "high"),
    ("ticket_priority[]", "[low, high]", "{low,high}"),
    ("\"Odd Kind\"", "\"it's\"", "it's"),
    ("\"Odd Kind\"[]", "[\"it's\"]", "{it's}"),
    ("own_elsewhere.mood", "calm", "calm"),
    ("own_elsewhere.mood[]", "[calm]", "{calm}"),
    ("own_elsewhere.\"Mood 2\"", "a", "a"),
    (
        "uuid",
        "5a2b8b0e-3a3c-4a57-9d3c-2d6d1c1b7a11",
        "5a2b8b0e-3a3c-4a57-9d3c-2d6d1c1b7a11",
    ),
    ("inet", "10.0.0.1/8", "10.0.0.1/8"),
    ("inet[]", "[10.0.0.1]", "{10.0.0.1}"),
    ("cidr", "10.0.0.0/8", "10.0.0.0/8"),
    ("macaddr", "'08:00:2b:01:02:03'", "08:00:2b:01:02:03"),
    ("@citext", "Ann", "Ann"),
    ("@citext[]", "[Ann]", "{Ann}"),
    ("int4range", "'[1,5)'", "[1,5)"),
    (
        "daterange",
        "'[2024-01-01,2024-02-01)'",
        "[2024-01-01,2024-02-01)",
    ),
    ("tstzrange", "'[,)'", "(,)"),
    ("int4multirange", "'{[1,3),[5,7)}'", "{[1,3),[5,7)}"),
    ("interval", "1 day 02:00:00", "P1DT2H"),
    ("interval", "3 days", "P3D"),
    ("interval(0)", "1 minute", "PT1M"),
    ("bit(4)", "'0101'", "0101"),
    ("bit", "'1'", "1"),
    ("bit varying(5)", "'101'", "101"),
    ("money", "12.5", "$12.50"),
    ("score", "7", "7"),
    ("short_name", "abc", "abc"),
    ("loud", "high", "high"),
    ("network", "10.0.0.1", "10.0.0.1/32"),
    ("point", "'(1,2)'", "(1,2)"),
    ("tsvector", "'a b'", "'a' 'b'"),
    ("xml", "<a/>", "<a/>"),
    ("@hstore", "'a=>1'", "\"a\"=>\"1\""),
    ("@ltree", "a.b", "a.b"),
    ("pair", "'(1,x)'", "(1,x)"),
    ("time with time zone", "'10:00:00+02'", "10:00:00+02"),
    ("character(4)", "ab", "ab  "),
    ("character varying(3)", "abc", "abc"),
    ("character varying[]", "[a, b]", "{a,b}"),
];

async fn types(db: &Db) {
    for sql in [
        "CREATE TYPE ticket_priority AS ENUM ('low', 'high')",
        "CREATE TYPE \"Odd Kind\" AS ENUM ('it''s')",
        "CREATE TYPE pair AS (a integer, b text)",
        "CREATE DOMAIN score AS integer CHECK (VALUE > 0)",
        "CREATE DOMAIN short_name AS varchar(3)",
        "CREATE DOMAIN loud AS ticket_priority CHECK (VALUE = 'high')",
        "CREATE DOMAIN network AS inet",
    ] {
        run(db, sql).await;
    }
}

#[tokio::test]
async fn a_text_goes_into_a_column_of_any_type() {
    let Some(db) = pg("own_fixture_types").await else {
        return;
    };
    let db = &db;
    types(db).await;
    for extension in ["citext", "hstore", "ltree"] {
        let sql = format!("CREATE EXTENSION IF NOT EXISTS {extension} SCHEMA public");
        // Refused when another test makes it at the same time; then it is there.
        raw::execute(&sql).run().on(db).await.ok();
    }
    for sql in [
        "DROP SCHEMA IF EXISTS own_elsewhere CASCADE",
        "CREATE SCHEMA own_elsewhere",
        "CREATE TYPE own_elsewhere.mood AS ENUM ('calm', 'loud')",
        "CREATE TYPE own_elsewhere.\"Mood 2\" AS ENUM ('a')",
    ] {
        run(db, sql).await;
    }
    let mut wrong = Vec::new();
    for (at, (ty, yaml, want)) in TYPES.into_iter().enumerate() {
        let ty = match ty.strip_prefix('@') {
            Some(ty) => {
                let name = ty.trim_end_matches("[]");
                let schema =
                    "SELECT extnamespace::regnamespace::text FROM pg_extension WHERE extname = $1";
                let schema = raw::query::<(String,)>(schema).bind(name);
                let (schema,) = schema.one().on(db).await.unwrap();
                format!("{schema}.{ty}")
            }
            None => ty.to_owned(),
        };
        let table = format!("holders_{at}");
        run(
            db,
            &format!("CREATE TABLE {table} (id bigserial PRIMARY KEY, \"a b\" {ty})"),
        )
        .await;
        let file = format!("one: {{ \"a b\": {yaml} }}\nnone: {{ \"a b\": null }}\n");
        if let Err(error) = load(db, "types", &[(&table, file)]).await {
            wrong.push(format!("{ty}: {error}"));
            continue;
        }
        let read = format!("SELECT \"a b\"::text FROM {table} WHERE \"a b\" IS NOT NULL");
        let (got,) = raw::query::<(String,)>(&read).one().on(db).await.unwrap();
        // Other suites drop the extensions, and a column of one of their types would stop them.
        run(db, &format!("DROP TABLE {table}")).await;
        // `bpchar` loses its blanks as a text.
        if got.trim_end() != want.trim_end() {
            wrong.push(format!("{ty}: {got}, not {want}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A value its column has no room for is refused, as an `INSERT` refuses it, and never cut.
#[tokio::test]
async fn a_text_that_does_not_fit_is_refused() {
    let Some(db) = pg("own_fixture_misfits").await else {
        return;
    };
    types(&db).await;
    let values = [
        ("ticket_priority", "none"),
        ("bit(4)", "'01'"),
        ("bit(4)", "'010101'"),
        ("bit varying(2)", "'010101'"),
        ("character varying(3)", "abcdef"),
        ("character(3)", "abcdef"),
        ("short_name", "abcdef"),
        ("loud", "low"),
        ("inet", "nowhere"),
    ];
    for (at, (ty, yaml)) in values.into_iter().enumerate() {
        let table = format!("misfits_{at}");
        run(
            &db,
            &format!("CREATE TABLE {table} (id bigserial PRIMARY KEY, v {ty})"),
        )
        .await;
        let file = format!("one: {{ v: {yaml} }}\n");
        let loaded = load(&db, "misfits", &[(&table, file)]).await;
        assert!(loaded.is_err(), "{ty} took {yaml}");
    }
}

/// The type a polymorphic reference names, and a key that is a text.
#[tokio::test]
async fn a_polymorphic_type_may_be_an_enum() {
    let Some(db) = pg("own_fixture_morphs").await else {
        return;
    };
    for sql in [
        "CREATE TYPE owner_kind AS ENUM ('User', 'Team')",
        "CREATE TABLE owned (id bigserial PRIMARY KEY, owner_id bigint, owner_type owner_kind)",
    ] {
        run(&db, sql).await;
    }
    let file = "one: { owner: ann (User) }\n".to_owned();
    load(&db, "morphs", &[("owned", file)]).await.unwrap();
    let read = "SELECT owner_type::text FROM owned";
    let (got,) = raw::query::<(String,)>(read).one().on(&db).await.unwrap();
    assert_eq!(got, "User");
}

#[db_enum(native = "typed_priority")]
pub enum Priority {
    Low,
    High,
}

#[model(table_name = "typed_tickets")]
pub struct TypedTicket {
    pub id: Id<TypedTicket>,
    pub priority: Priority,
    pub before: Option<Priority>,
    pub seen: Vec<Priority>,
}

/// The files that go through a model.
#[tokio::test]
async fn a_native_enum_of_a_model_takes_its_text() {
    let Some(db) = pg("own_fixture_typed").await else {
        return;
    };
    for sql in [
        "CREATE TYPE typed_priority AS ENUM ('low', 'high')",
        "CREATE TABLE typed_tickets (id bigserial PRIMARY KEY, \
         priority typed_priority NOT NULL, before typed_priority, seen typed_priority[] NOT NULL)",
    ] {
        run(&db, sql).await;
    }
    let file = "a: { priority: high, before: low, seen: [low, high] }\nb: { priority: low, before: null, seen: [] }\n";
    let set = Fixtures::new().table::<TypedTicket>(file).unwrap();
    set.load().on(&db).await.unwrap();
    let high = TypedTicket::filter(TypedTicket::priority.eq(Priority::High));
    let high = high.first().on(&db).await.unwrap().unwrap();
    assert_eq!(high.before, Some(Priority::Low));
    assert_eq!(high.seen, [Priority::Low, Priority::High]);
}

#[model(table_name = "joined_posts")]
#[has_and_belongs_to_many(tags: JoinedTag, join_table = "joined_posts_tags", foreign_key = "post_id", association_foreign_key = "tag_id")]
pub struct JoinedPost {
    pub id: Id<JoinedPost>,
}

#[model(table_name = "joined_tags")]
pub struct JoinedTag {
    pub id: Id<JoinedTag>,
}

const JOINED_FILE: &str = "\
one: { post: hello, tag: rust, kind: high, kinds: [low, high], token: 7d444840-9dc0-11d1-b245-5ffdce74fad2, \
seen_on: 2024-02-03, weight: 2, \"a b\": 10.0.0.1 }
two: { post: hello, tag: orm, kind: null, kinds: null, token: null, seen_on: null, weight: null, \"a b\": null }
";

fn joined(yaml: &str) -> Fixtures {
    Fixtures::new()
        .table::<JoinedPost>("hello: {}\n")
        .unwrap()
        .table::<JoinedTag>("rust: {}\norm: {}\n")
        .unwrap()
        .join_table(JoinedPost::tags, yaml)
        .unwrap()
        .join_source_ref(JoinedPost::tags, "post")
        .join_target_ref(JoinedPost::tags, "tag")
}

/// The columns a join table has beside its two keys, which no model describes.
#[tokio::test]
async fn a_join_table_takes_the_types_of_its_columns() {
    let Some(db) = pg("own_fixture_joined").await else {
        return;
    };
    for sql in [
        "CREATE TYPE joined_kind AS ENUM ('low', 'high')",
        "CREATE TABLE joined_posts (id bigserial PRIMARY KEY)",
        "CREATE TABLE joined_tags (id bigserial PRIMARY KEY)",
        "CREATE TABLE joined_posts_tags (post_id bigint, tag_id bigint, kind joined_kind, \
         kinds joined_kind[], token uuid, seen_on date, weight numeric, \"a b\" inet, \
         created_at timestamp)",
    ] {
        run(&db, sql).await;
    }
    joined(JOINED_FILE).load().on(&db).await.unwrap();
    let read = "SELECT concat_ws(' ', kind, kinds, token, seen_on, weight, \"a b\", \
                created_at IS NOT NULL) FROM joined_posts_tags ORDER BY kind";
    let got = raw::query::<(String,)>(read).all().on(&db).await.unwrap();
    let got: Vec<&str> = got.iter().map(|(row,)| row.as_str()).collect();
    assert_eq!(
        got,
        [
            "high {low,high} 7d444840-9dc0-11d1-b245-5ffdce74fad2 2024-02-03 2 10.0.0.1 t",
            "t",
        ]
    );
    let wrong = joined("one: { post: hello, tag: rust, kind: none }\n");
    assert!(wrong.load().on(&db).await.is_err());
}

#[model(table_name = "keyed_books")]
#[has_and_belongs_to_many(tags: KeyedTag, join_table = "keyed_books_tags", foreign_key = "book_id", association_foreign_key = "tag_id")]
#[has_and_belongs_to_many(marks: KeyedMark, join_table = "keyed_books_marks", foreign_key = "book_id", association_foreign_key = "mark_id")]
pub struct KeyedBook {
    pub id: Id<KeyedBook, uuid::Uuid>,
}

#[model(table_name = "keyed_tags")]
#[has_and_belongs_to_many(marks: KeyedMark, join_table = "keyed_tags_marks", foreign_key = "tag_id", association_foreign_key = "mark_id")]
pub struct KeyedTag {
    pub id: Id<KeyedTag, uuid::Uuid>,
}

#[model(table_name = "keyed_marks")]
#[has_and_belongs_to_many(tags: KeyedTag, join_table = "keyed_tags_marks", foreign_key = "mark_id", association_foreign_key = "tag_id")]
pub struct KeyedMark {
    pub id: Id<KeyedMark, String>,
}

#[model(table_name = "keyed_notes")]
#[belongs_to(mark: KeyedMark)]
pub struct KeyedNote {
    pub id: Id<KeyedNote>,
    pub mark_id: Id<KeyedMark, String>,
}

/// A label is the key of the row it names, as the type of that key.
#[tokio::test]
async fn a_label_is_a_uuid_or_a_text_where_the_key_is_one() {
    for db in dbs("own_fixture_keyed").await {
        let db = &db;
        let uuid = if db.dialect() == loco_orm::Dialect::Postgres {
            "uuid"
        } else {
            "char(36)"
        };
        for sql in [
            format!("CREATE TABLE keyed_books (id {uuid} PRIMARY KEY NOT NULL)"),
            format!("CREATE TABLE keyed_tags (id {uuid} PRIMARY KEY NOT NULL)"),
            "CREATE TABLE keyed_marks (id varchar PRIMARY KEY NOT NULL)".to_owned(),
            format!(
                "CREATE TABLE keyed_books_tags (book_id {uuid} NOT NULL REFERENCES keyed_books, \
                 tag_id {uuid} NOT NULL REFERENCES keyed_tags)"
            ),
            format!(
                "CREATE TABLE keyed_books_marks (book_id {uuid} NOT NULL REFERENCES keyed_books, \
                 mark_id varchar NOT NULL REFERENCES keyed_marks)"
            ),
            format!(
                "CREATE TABLE keyed_tags_marks (tag_id {uuid} NOT NULL REFERENCES keyed_tags, \
                 mark_id varchar NOT NULL REFERENCES keyed_marks)"
            ),
            "CREATE TABLE keyed_notes (id bigint PRIMARY KEY, \
             mark_id varchar NOT NULL REFERENCES keyed_marks)"
                .to_owned(),
        ] {
            run(db, &sql).await;
        }
        let (rust, orm) = (identify_uuid("rust"), identify_uuid("orm"));
        let bold = identify("bold").to_string();
        let set = Fixtures::new()
            .table::<KeyedBook>("one: { tags: [rust, orm], marks: bold }\n")
            .unwrap()
            .habtm(KeyedBook::tags)
            .habtm(KeyedBook::marks)
            .table::<KeyedTag>("rust: {}\norm: {}\n")
            .unwrap()
            .table::<KeyedMark>("bold: { tags: [orm] }\nthin: { id: mine, tags: orm }\n")
            .unwrap()
            .habtm(KeyedMark::tags)
            .table::<KeyedNote>("a: { mark: bold }\n")
            .unwrap()
            .refer(KeyedNote::mark)
            .join_table(KeyedTag::marks, "a: { tag: rust, mark: bold }\n")
            .unwrap()
            .join_source_ref(KeyedTag::marks, "tag")
            .join_target_ref(KeyedTag::marks, "mark");
        let rows = set.table_rows::<KeyedBook>(chrono::Utc::now()).unwrap();
        let shown = |table: &str| {
            let (_, rows) = rows.iter().find(|(t, _)| *t == table).unwrap();
            rows.iter().map(|r| r[0].1.clone()).collect::<Vec<_>>()
        };
        assert_eq!(
            shown("keyed_books_tags"),
            [rust.to_string(), orm.to_string()]
        );
        assert_eq!(shown("keyed_books_marks"), [identify("bold")]);

        set.load().on(db).await.unwrap();
        let book = KeyedBook::find(Id::new(identify_uuid("one")));
        let book = book.on(db).await.unwrap();
        let tags = book.related(KeyedBook::tags).all().on(db).await.unwrap();
        let mut tags: Vec<_> = tags.iter().map(|t| t.id.into_inner()).collect();
        tags.sort_unstable();
        let mut want = [rust, orm];
        want.sort_unstable();
        assert_eq!(tags, want);
        let marks = book.related(KeyedBook::marks).all().on(db).await.unwrap();
        assert_eq!(
            marks.iter().map(|m| m.id.to_string()).collect::<Vec<_>>(),
            [bold.clone()]
        );
        let note = KeyedNote::query().first().on(db).await.unwrap().unwrap();
        assert_eq!(note.mark_id.to_string(), bold);
        for (tag, want) in [
            (rust, vec![bold.clone()]),
            (orm, vec![bold.clone(), "mine".to_owned()]),
        ] {
            let tag = KeyedTag::find(Id::new(tag)).on(db).await.unwrap();
            let marks = tag.related(KeyedTag::marks).all().on(db).await.unwrap();
            let mut marks: Vec<_> = marks.iter().map(|m| m.id.to_string()).collect();
            marks.sort_unstable();
            assert_eq!(marks, want);
        }
    }
}
