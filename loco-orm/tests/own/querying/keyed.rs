//! Values that are more than one bind, or a bind with a type of its own.
use super::*;
use loco_orm::{raw, ByKey};

#[model(table_name = "places", primary_key = (row_no, col_no))]
pub struct Place {
    pub row_no: i64,
    pub col_no: i64,
    pub name: String,
}

/// A composite key is compared as a pair, in the order of its columns.
#[tokio::test]
async fn a_composite_key_binds_its_parts_in_order() {
    for options in targets("own_qk_places").await {
        let db = Db::connect_with(options).await.unwrap();
        run(&db, "CREATE TABLE places (row_no bigint, col_no bigint, name text NOT NULL, PRIMARY KEY (row_no, col_no))").await;
        run(
            &db,
            "INSERT INTO places VALUES (1, 2, 'a'), (2, 1, 'b'), (3, 4, 'c'), (4, 3, 'd')",
        )
        .await;
        let names = |found: Vec<Place>| {
            let mut names: Vec<_> = found.into_iter().map(|p| p.name).collect();
            names.sort();
            names
        };
        assert_eq!(Place::find((2, 1)).on(&db).await.unwrap().name, "b");
        let found = Place::find_many([(1, 2), (3, 4)]).on(&db).await.unwrap();
        assert_eq!(names(found), ["a", "c"]);
        let missing = Place::find_many([(1, 2), (4, 4)]).on(&db).await;
        assert!(matches!(missing, Err(Error::NotFound { .. })));
        assert!(Place::query().contains((3, 4)).on(&db).await.unwrap());
        assert!(!Place::query().contains((4, 4)).on(&db).await.unwrap());
        db.close().await;
    }
}

/// A list of pairs is written in another form past 2000 of them, and finds the same rows.
#[tokio::test]
async fn a_list_of_pairs_of_any_length_finds_its_rows() {
    for options in targets("own_qk_pairs").await {
        let db = Db::connect_with(options).await.unwrap();
        run(&db, "CREATE TABLE places (row_no bigint, col_no bigint, name text NOT NULL, PRIMARY KEY (row_no, col_no))").await;
        run(
            &db,
            "INSERT INTO places VALUES (1, 2, 'a'), (2, 1, 'b'), (3, 4, 'c'), (4, 3, 'd')",
        )
        .await;
        for length in [2, 2_000, 2_001] {
            let pairs = || {
                [(1, 2), (4, 3)]
                    .into_iter()
                    .chain((5..length + 3).map(|n| (n, n)))
            };
            assert_eq!(i64::try_from(pairs().count()).unwrap(), length);
            let sent = support::statements(&db);
            let key = || (Place::row_no, Place::col_no);
            for (cond, want) in [
                (key().in_list(pairs()), ["a", "d"]),
                (key().not_in_list(pairs()), ["b", "c"]),
            ] {
                let names = Place::filter(cond).order(Place::name).pluck(Place::name);
                assert_eq!(names.on(&db).await.unwrap(), want, "{length}");
                let sql = sent.all().pop().unwrap();
                assert_eq!(sql.contains("IN (VALUES ("), length > 2_000, "{length}");
            }
        }
        db.close().await;
    }
}

#[db_enum(native = "own_mood")]
pub enum Mood {
    #[stored("sad")]
    Sad,
    #[stored("ok")]
    Okay,
}

#[model(table_name = "faces")]
pub struct Face {
    pub id: Id<Face>,
    pub mood: Option<Mood>,
}

/// PostgreSQL takes a label only as a value of the enum's type, `NULL` included.
#[tokio::test]
async fn a_native_enum_is_bound_as_its_type() {
    for options in targets("own_qk_faces").await.into_iter().skip(1) {
        let db = Db::connect_with(options).await.unwrap();
        run(&db, "CREATE TYPE own_mood AS ENUM ('sad', 'ok')").await;
        run(
            &db,
            "CREATE TABLE faces (id bigserial PRIMARY KEY, mood own_mood DEFAULT 'sad')",
        )
        .await;
        for mood in [Some(Mood::Okay), None, Some(Mood::Sad)] {
            let made = Face::new().set(Face::mood, mood).create().on(&db).await;
            assert_eq!(made.unwrap().mood, mood);
        }
        let okay = Face::filter(Face::mood.eq(Mood::Okay));
        assert_eq!(okay.count().on(&db).await.unwrap(), 1);
        let either = Face::filter(Face::mood.in_list([Mood::Okay, Mood::Sad]));
        assert_eq!(either.count().on(&db).await.unwrap(), 2);
        db.close().await;
    }
}

/// Rails `sanitize_sql_array`: a time is written to the second when it has no fraction.
#[test]
fn a_time_is_written_into_a_condition() {
    use chrono::{TimeZone, Utc};
    let quoted = |cond: raw::RawCond| cond.sanitized(Dialect::Postgres).unwrap();
    let at = Utc.with_ymd_and_hms(2024, 5, 6, 7, 8, 9).unwrap();
    assert_eq!(
        quoted(raw::condition("a = ?").bind(at)),
        "a = '2024-05-06 07:08:09'"
    );
    let later = at + chrono::Duration::microseconds(120);
    let said = quoted(raw::condition("a = ?").bind(later));
    assert!(
        said.starts_with("a = '2024-05-06 07:08:09.000120"),
        "{said}"
    );
}

#[model(table_name = "samples")]
pub struct Sample {
    pub id: Id<Sample>,
    pub levels: Vec<f32>,
}

/// A list of four-byte floats keeps each value, the ones that are no number too.
#[tokio::test]
async fn a_list_of_short_floats_comes_back_as_written() {
    for options in targets("own_qk_samples").await.into_iter().skip(1) {
        let db = Db::connect_with(options).await.unwrap();
        run(
            &db,
            "CREATE TABLE samples (id bigserial PRIMARY KEY, levels real[] NOT NULL)",
        )
        .await;
        let levels = vec![0.1, -2.5, f32::NAN, f32::INFINITY, f32::NEG_INFINITY];
        let made = Sample::new()
            .set(Sample::levels, levels.clone())
            .create()
            .on(&db)
            .await
            .unwrap();
        let read = Sample::find(made.id).on(&db).await.unwrap().levels;
        assert_eq!(format!("{read:?}"), format!("{levels:?}"));
        let same = Sample::filter(Sample::levels.eq(vec![0.1, -2.5]));
        assert_eq!(same.count().on(&db).await.unwrap(), 0);
        db.close().await;
    }
}

#[model(table_name = "shops", default_scope = ranked)]
pub struct Ranked {
    pub id: Id<Ranked>,
    pub name: String,
    pub rank: i64,
}

fn ranked(query: Query<Ranked>) -> Query<Ranked> {
    query.filter(Ranked::rank.gt(0))
}

/// Rails `Model.unscoped { .. }`: the model without its default scope, whatever scope was open.
#[tokio::test]
async fn unscoped_drops_the_default_scope() {
    for db in shops("own_qk_unscoped").await {
        assert_eq!(Ranked::query().count().on(&db).await.unwrap(), 1);
        let scope = Ranked::filter(Ranked::name.eq("North")).scoping();
        assert_eq!(scope.unscoped().count().on(&db).await.unwrap(), 2);
    }
}

#[model(table_name = "main.\"a.b\"")]
pub struct Dotted {
    pub id: Id<Dotted>,
}

/// A dot inside a quoted part of a table's name belongs to the name.
#[test]
fn a_quoted_part_of_a_table_name_stays_whole() {
    let sql = Dotted::query().to_sql(Dialect::Sqlite).unwrap();
    assert!(sql.contains(r#"FROM "main"."a.b""#), "{sql}");
}

#[model(
    table_name = "berths",
    primary_key = (dock, slot),
    default_scope = open_berths
)]
pub struct Berth {
    pub dock: String,
    pub slot: i32,
    pub closed: bool,
}

fn open_berths(q: Query<Berth>) -> Query<Berth> {
    q.filter(Berth::closed.eq(false))
}

/// Rails `berths(:label)`: found by its key whatever the types of the key's columns, and past a default scope.
#[tokio::test]
async fn a_fixture_of_a_composite_key_is_found() {
    use loco_orm::fixtures::Fixtures;
    let text = "
open:
  dock: north
  slot: 1
  closed: false
shut:
  dock: south
  slot: 2
  closed: true
";
    let fixtures = Fixtures::new().table::<Berth>(text).unwrap();
    for options in targets("own_qk_berths").await {
        let db = Db::connect_with(options).await.unwrap();
        run(&db, "CREATE TABLE berths (dock text, slot integer, closed boolean NOT NULL, PRIMARY KEY (dock, slot))").await;
        fixtures.load().on(&db).await.unwrap();
        for (label, dock) in [("open", "north"), ("shut", "south")] {
            let found = fixtures.get_composite::<Berth>(label).on(&db).await;
            assert_eq!(found.unwrap().dock, dock);
        }
    }
    let wrong = "one:\n  dock: north\n  slot: first\n";
    let wrong = Fixtures::new().table::<Berth>(wrong).unwrap();
    let refused = wrong.composite_key::<Berth>("one").unwrap_err();
    assert!(refused.to_string().contains("`first`"), "{refused}");
}

#[db_enum]
pub enum Firm {
    #[stored("Large")]
    Large,
}

#[model(table_name = "firms", sti(column = kind))]
pub struct AnyFirm {
    pub id: Id<AnyFirm>,
    pub kind: Option<Firm>,
    pub name: Option<String>,
    #[transient]
    pub note: Option<String>,
}

const fn fifty() -> i64 {
    50
}

fn noted() -> String {
    "large".to_owned()
}

#[model(table_name = "firms", sti(column = kind, kinds = [Firm::Large], within = [AnyFirm]))]
pub struct LargeFirm {
    pub id: Id<LargeFirm>,
    pub kind: Firm,
    pub name: Option<String>,
    #[transient]
    #[column(initial = fifty)]
    pub size: i64,
    #[transient]
    #[column(initial = noted)]
    pub note: String,
}

/// Rails `Company.new(..).becomes(LargeClient)`: what the first never had starts as in the second.
#[tokio::test]
async fn a_new_record_becomes_one_with_its_own_attributes() {
    for options in targets("own_qk_becomes").await {
        let db = Db::connect_with(options).await.unwrap();
        run(
            &db,
            "CREATE TABLE firms (id bigint PRIMARY KEY, kind text, name text)",
        )
        .await;
        let firm = AnyFirm::new()
            .set(AnyFirm::name, "Acme")
            .set(AnyFirm::note, "mine".to_owned());
        let firm = firm.new_record(&db).await.unwrap();
        assert_eq!(firm.get(AnyFirm::note).as_deref(), Some("mine"));
        let large = firm.becomes::<LargeFirm>();
        assert_eq!(large.get(LargeFirm::name).as_deref(), Some("Acme"));
        assert_eq!(large.get(LargeFirm::size), Some(50));
        assert_eq!(large.get(LargeFirm::note).as_deref(), Some("mine"));
    }
}

/// Rails' `<=>` of two records is that of their keys.
#[test]
fn records_by_key_are_put_in_order() {
    let place = |row_no, col_no, name: &str| {
        let name = name.to_owned();
        ByKey(Place {
            row_no,
            col_no,
            name,
        })
    };
    let mut places = [place(2, 1, "a"), place(1, 2, "b"), place(1, 1, "c")];
    places.sort();
    assert_eq!(places.map(|p| p.0.name), ["c", "b", "a"]);
    assert!(place(1, 1, "z") < place(1, 2, "a"));
}

#[model(table_name = "own_qk_named", alias_attribute(heading = "name"))]
pub struct Named {
    pub id: Id<Named>,
    pub name: String,
    #[transient]
    pub note: String,
}

/// Rails' `has_attribute?` of a new record: its columns, transients and aliases.
#[tokio::test]
async fn an_unsaved_record_knows_its_attributes() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    let new = Named::new()
        .set(Named::name, "a")
        .new_record(&db)
        .await
        .unwrap();
    for name in ["id", "name", "note", "heading"] {
        assert!(new.has_attribute(name), "{name}");
    }
    assert!(!new.has_attribute("title"));
}
