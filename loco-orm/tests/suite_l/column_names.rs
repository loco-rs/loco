//! Records are read by column name wherever the select list is not the library's own: SQL the
//! caller wrote, and the `"table".*` of a `select_star` model. Every table here has its columns in
//! another order than the struct, and one the struct does not know. SQLite always, PostgreSQL when
//! `ORM_PG_URL` is set.
#![allow(clippy::unwrap_used, reason = "test code")]

use crate::common::dbs;
use crate::scratch;
use loco_orm::prelude::*;
use loco_orm::raw::{self, WithValues};

/// Reversed, with a column the struct does not know in the middle.
#[model(table_name = "cn_notes")]
pub struct Note {
    pub id: Id<Note>,
    pub fst: String,
    pub snd: Option<String>,
}

#[model(table_name = "cn_notes", callbacks)]
pub struct Hooked {
    pub id: Id<Hooked>,
    pub fst: String,
    pub snd: Option<String>,
}

impl Callbacks for Hooked {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.after_find(|row| assert_eq!(row.fst, format!("f{}", *row.id.get())));
    }
}

#[derive(Row, Debug, PartialEq)]
struct Line {
    fst: String,
    snd: Option<String>,
}

#[model(table_name = "cn_owners", select_star)]
#[has_many(pets: Pet, foreign_key = owner_id)]
#[has_many(tags: Tag, through = pets, source = tags)]
pub struct Owner {
    pub id: Id<Owner>,
    pub fst: Option<String>,
    pub snd: Option<String>,
}

#[model(table_name = "cn_pets", select_star)]
#[belongs_to(owner: Owner)]
#[has_many(tags: Tag, foreign_key = pet_id)]
pub struct Pet {
    pub id: Id<Pet>,
    pub owner_id: Id<Owner>,
    pub fst: Option<String>,
    pub snd: Option<String>,
}

#[model(table_name = "cn_tags", select_star)]
#[belongs_to(pet: Pet)]
pub struct Tag {
    pub id: Id<Tag>,
    pub pet_id: Id<Pet>,
    pub fst: Option<String>,
    pub snd: Option<String>,
}

async fn send(db: &impl loco_orm::Primary, sql: &str) {
    raw::execute(sql).run().on(db).await.unwrap();
}

fn key(db: &Db) -> &'static str {
    match db.dialect() {
        loco_orm::Dialect::Postgres => "bigserial PRIMARY KEY",
        _ => "integer PRIMARY KEY",
    }
}

/// `cn_notes` with `rows` rows, on every database.
async fn notes(name: &str, rows: i64) -> Vec<Db> {
    let all = dbs(name).await;
    for db in &all {
        fill(db, rows).await;
    }
    all
}

async fn fill(db: &Db, rows: i64) {
    let key = key(db);
    send(
        db,
        &format!("CREATE TABLE cn_notes (snd text, other text, fst text NOT NULL, id {key})"),
    )
    .await;
    for n in 1..=rows {
        send(
            db,
            &format!(
                "INSERT INTO cn_notes (id, fst, snd, other) VALUES ({n}, 'f{n}', 's{n}', 'x')"
            ),
        )
        .await;
    }
}

fn is(note: &Note, n: i64) {
    assert_eq!(
        (*note.id.get(), note.fst.as_str(), note.snd.as_deref()),
        (n, format!("f{n}").as_str(), Some(format!("s{n}").as_str()))
    );
}

const ALL: &str = "SELECT * FROM cn_notes ORDER BY id";
const ONE: &str = "SELECT * FROM cn_notes WHERE id = 2";

#[tokio::test]
async fn raw_all() {
    // More rows than one batch of a long read.
    for db in notes("cn_all", 300).await {
        let found = raw::query::<Note>(ALL).all().on(&db).await.unwrap();
        assert_eq!(found.len(), 300);
        for (note, n) in found.iter().zip(1..) {
            is(note, n);
        }
    }
}

#[tokio::test]
async fn raw_first_one_and_sole() {
    for db in notes("cn_first", 2).await {
        is(&raw::query(ALL).first().on(&db).await.unwrap().unwrap(), 1);
        is(&raw::query(ONE).one().on(&db).await.unwrap(), 2);
        is(&raw::query(ONE).sole().on(&db).await.unwrap(), 2);
    }
}

#[tokio::test]
async fn raw_in_a_transaction_and_on_a_connection() {
    for db in notes("cn_tx", 2).await {
        let tx = db
            .transaction(async |tx| raw::query::<Note>(ONE).one().on(tx).await)
            .await;
        is(&tx.unwrap(), 2);
        let connection = db.acquire().await.unwrap();
        is(&raw::query(ONE).one().on(&connection).await.unwrap(), 2);
    }
}

#[tokio::test]
async fn raw_with_callbacks() {
    for db in notes("cn_hooked", 2).await {
        let found = raw::query::<Hooked>(ALL).all().on(&db).await.unwrap();
        assert_eq!((*found[1].id.get(), found[1].fst.as_str()), (2, "f2"));
        assert_eq!(found[1].snd.as_deref(), Some("s2"));
    }
}

#[tokio::test]
async fn raw_returning() {
    for db in notes("cn_returning", 1).await {
        let note = raw::query("UPDATE cn_notes SET other = 'y' RETURNING *");
        is(&note.one().on(&db).await.unwrap(), 1);
        let note =
            raw::query("INSERT INTO cn_notes (id, fst, snd) VALUES (7, 'f7', 's7') RETURNING *");
        is(&note.one().on(&db).await.unwrap(), 7);
    }
}

/// The cache keeps the rows of a text; each type reads them its own way.
#[tokio::test]
async fn raw_from_the_query_cache() {
    for db in notes("cn_cache", 2).await {
        db.cached(async |db| {
            let tuple: (Option<String>, Option<String>, String, i64) =
                raw::query(ONE).one().on(db).await.unwrap();
            assert_eq!(tuple, (Some("s2".into()), Some("x".into()), "f2".into(), 2));
            for _ in 0..2 {
                is(&raw::query(ONE).one().on(db).await.unwrap(), 2);
                let line: Line = raw::query(ONE).one().on(db).await.unwrap();
                assert_eq!((line.fst.as_str(), line.snd.as_deref()), ("f2", Some("s2")));
            }
            assert_eq!(db.stats().hits, 4);
        })
        .await;
    }
}

/// Rails: `find_by_sql("SELECT * FROM posts JOIN comments ..")` keeps the last column of a name.
#[tokio::test]
async fn the_last_column_of_a_name_wins() {
    for db in notes("cn_last", 1).await {
        send(&db, "CREATE TABLE cn_others (id integer, fst text)").await;
        send(&db, "INSERT INTO cn_others VALUES (9, 'f9')").await;
        let sql = "SELECT cn_others.*, n.* FROM cn_notes n JOIN cn_others ON 1 = 1";
        is(&raw::query(sql).one().on(&db).await.unwrap(), 1);
        let sql = "SELECT n.*, 'last' AS fst FROM cn_notes n";
        let note: Note = raw::query(sql).one().on(&db).await.unwrap();
        assert_eq!((*note.id.get(), note.fst.as_str()), (1, "last"));
        let line: Line = raw::query(sql).one().on(&db).await.unwrap();
        assert_eq!(line.fst, "last");
    }
}

/// `SELECT 7 AS title`: Rails casts what the statement returns to the attribute's type.
#[tokio::test]
async fn an_integer_for_a_text_field_is_written_out() {
    for db in notes("cn_cast", 1).await {
        let sql = "SELECT id, 7 AS fst, count(*) AS snd FROM cn_notes GROUP BY id";
        let note: Note = raw::query(sql).one().on(&db).await.unwrap();
        assert_eq!((note.fst.as_str(), note.snd.as_deref()), ("7", Some("1")));
        let line: Line = raw::query(sql).one().on(&db).await.unwrap();
        assert_eq!((line.fst.as_str(), line.snd.as_deref()), ("7", Some("1")));
    }
}

#[tokio::test]
async fn a_missing_column_is_named() {
    let missing = |error: Error, on: &str, name: &str| {
        let Error::Decode {
            model,
            column,
            message,
        } = error
        else {
            unreachable!("{error:?}")
        };
        assert_eq!((model, column.as_str()), (on, name));
        assert_eq!(message, "the statement returned no column of that name");
    };
    for db in notes("cn_missing", 1).await {
        let read = async |sql: &str| raw::query::<Note>(sql).all().on(&db).await;
        let error = read("SELECT id, snd FROM cn_notes").await.unwrap_err();
        missing(error, "Note", "fst");
        // NULL would be a value the database never gave.
        let error = read("SELECT id, fst FROM cn_notes").await.unwrap_err();
        missing(error, "Note", "snd");
        // Names are compared as written.
        let error = read("SELECT id, fst, snd AS \"SND\" FROM cn_notes").await;
        missing(error.unwrap_err(), "Note", "snd");
        let line = raw::query::<Line>("SELECT snd FROM cn_notes").one();
        missing(line.on(&db).await.unwrap_err(), "Line", "fst");
        // Nothing was read.
        let none = read("SELECT id FROM cn_notes WHERE id = 0").await.unwrap();
        assert!(none.is_empty());
    }
}

#[tokio::test]
async fn a_model_with_values() {
    for db in notes("cn_values", 2).await {
        let sql = "SELECT cn_notes.*, 7, id * 10 AS ten FROM cn_notes WHERE id = 2";
        let row: WithValues<Note, (i64, i64)> = raw::query(sql).one().on(&db).await.unwrap();
        is(&row.model, 2);
        assert_eq!(row.values, (7, 20));

        #[derive(Row)]
        struct Extra {
            ten: i64,
            other: String,
        }
        let sql = "SELECT id * 10 AS ten, cn_notes.* FROM cn_notes WHERE id = 2";
        let row: WithValues<Note, Extra> = raw::query(sql).one().on(&db).await.unwrap();
        is(&row.model, 2);
        assert_eq!((row.values.ten, row.values.other.as_str()), (20, "x"));

        // The last column is the model's own, not an extra value.
        let error = raw::query::<WithValues<Note, (i64,)>>(sql)
            .one()
            .on(&db)
            .await
            .unwrap_err()
            .to_string();
        assert!(error.contains("`id`") && error.contains("last"), "{error}");
    }
}

/// A source the caller wrote: the select list is the library's and names the columns.
#[tokio::test]
async fn a_source_written_by_the_caller() {
    for db in notes("cn_source", 2).await {
        let query = Note::query()
            .from_raw("(SELECT * FROM cn_notes) cn_notes")
            .find_by(Note::snd.eq("s2"));
        is(&query.on(&db).await.unwrap().unwrap(), 2);
        let query = Note::query()
            .from_text("(SELECT * FROM cn_notes WHERE id = 2) cn_notes")
            .all();
        is(&query.on(&db).await.unwrap()[0], 2);
        let twice = Note::query().union_all(Note::query()).all();
        assert_eq!(twice.on(&db).await.unwrap().len(), 4);
    }
}

/// The same text again after another connection changed the table, on the connection that prepared it.
#[tokio::test]
async fn a_table_changed_under_a_prepared_statement() {
    let path = scratch::path(format!("loco-orm-names-{}.db", std::process::id()));
    let file = Db::connect(&format!("sqlite://{}", path.display()))
        .await
        .unwrap();
    let postgres = crate::common::pg("cn_drift").await;
    for db in [Some(file), postgres].into_iter().flatten() {
        fill(&db, 2).await;
        let connection = db.acquire().await.unwrap();
        let read = async || {
            is(&raw::query(ONE).one().on(&connection).await.unwrap(), 2);
            // The library's own list names its columns.
            is(&Note::find(2).on(&connection).await.unwrap(), 2);
        };
        for _ in 0..8 {
            read().await;
        }
        for change in [
            "DROP COLUMN other",
            "ADD COLUMN more text DEFAULT 'm'",
            "DROP COLUMN snd",
            "ADD COLUMN snd text DEFAULT 's2'",
        ] {
            send(&db, &format!("ALTER TABLE cn_notes {change}")).await;
            if change != "DROP COLUMN snd" {
                read().await;
                read().await;
            }
        }
    }
}

/// Tables of `select_star` models: an owner of two pets with two tags each.
async fn stars(name: &str) -> Vec<Db> {
    let all = dbs(name).await;
    for db in &all {
        let key = key(db);
        for (table, owner) in [
            ("cn_owners", ""),
            ("cn_pets", "owner_id bigint, "),
            ("cn_tags", "pet_id bigint, "),
        ] {
            send(
                db,
                &format!("CREATE TABLE {table} (snd text, other text, {owner}fst text, id {key})"),
            )
            .await;
        }
        send(
            db,
            "INSERT INTO cn_owners (id, fst, snd) VALUES (1, 'of', 'os')",
        )
        .await;
        for pet in [1, 2] {
            send(
                db,
                &format!(
                    "INSERT INTO cn_pets (id, owner_id, fst, snd) VALUES ({pet}, 1, 'pf', 'ps')"
                ),
            )
            .await;
            for tag in [10 * pet, 10 * pet + 1] {
                send(
                    db,
                    &format!("INSERT INTO cn_tags (id, pet_id, fst, snd) VALUES ({tag}, {pet}, 'tf', 'ts')"),
                )
                .await;
            }
        }
    }
    all
}

fn owner(row: &Owner) {
    assert_eq!(*row.id.get(), 1);
    assert_eq!(
        (row.fst.as_deref(), row.snd.as_deref()),
        (Some("of"), Some("os"))
    );
}

fn pet(row: &Pet) {
    assert_eq!(*row.owner_id.get(), 1);
    assert_eq!(
        (row.fst.as_deref(), row.snd.as_deref()),
        (Some("pf"), Some("ps"))
    );
}

fn tag(row: &Tag) {
    assert_eq!(*row.id.get() / 10, *row.pet_id.get());
    assert_eq!(
        (row.fst.as_deref(), row.snd.as_deref()),
        (Some("tf"), Some("ts"))
    );
}

#[tokio::test]
async fn select_star_reads() {
    for db in &stars("cn_star").await {
        owner(&Owner::find(1).on(db).await.unwrap());
        owner(&Owner::query().first().on(db).await.unwrap().unwrap());
        owner(
            &Owner::query()
                .order(Owner::snd.asc())
                .all()
                .on(db)
                .await
                .unwrap()[0],
        );
        owner(
            &raw::query("SELECT * FROM cn_owners")
                .one()
                .on(db)
                .await
                .unwrap(),
        );
        Pet::query()
            .find_each(async |row: Pet| {
                pet(&row);
                Ok(())
            })
            .on(db)
            .await
            .unwrap();
        let mut stream = Pet::query().stream().on(db).await.unwrap();
        while let Some(row) = stream.next().await.unwrap() {
            pet(&row);
        }
        for row in Pet::query().union(Pet::query()).all().on(db).await.unwrap() {
            pet(&row);
        }
        let newest = Tag::query().limit_per(Tag::pet_id, Tag::id.desc(), 1).all();
        for row in newest.on(db).await.unwrap() {
            tag(&row);
        }
        for row in Tag::query().last_n(3).on(db).await.unwrap() {
            tag(&row);
        }
    }
}

#[tokio::test]
async fn select_star_writes() {
    for db in &stars("cn_star_writes").await {
        let new = || Owner::new().set(Owner::fst, "of").set(Owner::snd, "os");
        let made = new().create().on(db).await;
        // The sequence of PostgreSQL has not seen the row the test wrote itself.
        let made = match made {
            Ok(made) => made,
            Err(_) => new().create().on(db).await.unwrap(),
        };
        let both = |row: &Owner, fst: &str| {
            assert_eq!(
                (row.fst.as_deref(), row.snd.as_deref()),
                (Some(fst), Some("os"))
            );
        };
        both(&made, "of");
        both(&made.reload().on(db).await.unwrap(), "of");
        let changed = made
            .change()
            .set(Owner::fst, "new")
            .update()
            .on(db)
            .await
            .unwrap();
        both(&changed, "new");
        for row in Owner::insert_all([new(), new()])
            .returning()
            .on(db)
            .await
            .unwrap()
        {
            both(&row, "of");
        }
        let again = Owner::new()
            .set(Owner::id, made.id)
            .set(Owner::fst, "up")
            .set(Owner::snd, "os");
        let row = Owner::upsert(again)
            .on_conflict(Owner::id)
            .update_all_columns();
        both(&row.returning().on(db).await.unwrap().unwrap(), "up");
    }
}

#[tokio::test]
async fn select_star_relations() {
    for db in &stars("cn_star_relations").await {
        let loaded = Owner::query()
            .includes(Owner::pets.includes(Pet::tags))
            .includes(Owner::tags)
            .all()
            .on(db)
            .await
            .unwrap();
        owner(&loaded[0]);
        assert_eq!((loaded[0].pets().len(), loaded[0].tags().len()), (2, 4));
        for row in loaded[0].pets() {
            pet(row);
            assert_eq!(row.tags().len(), 2);
            row.tags().iter().for_each(tag);
        }
        loaded[0].tags().iter().for_each(tag);

        let joined = Owner::query()
            .eager_load(Owner::pets)
            .all()
            .on(db)
            .await
            .unwrap();
        owner(&joined[0]);
        joined[0].pets().iter().for_each(pet);

        let one = Owner::query()
            .includes(Owner::pets.order(Pet::id.desc()).limit_per_parent(1))
            .all()
            .on(db)
            .await
            .unwrap();
        assert_eq!(one[0].pets().len(), 1);
        pet(&one[0].pets()[0]);

        let pets = Pet::query()
            .includes(Pet::owner)
            .all()
            .on(db)
            .await
            .unwrap();
        owner(pets[0].owner());
        for row in loaded[0].related(Owner::tags).all().on(db).await.unwrap() {
            tag(&row);
        }
    }
}

/// A column that is gone reads as NULL and the others keep their own values, whichever it was.
#[tokio::test]
async fn select_star_after_a_column_was_removed() {
    for db in &stars("cn_star_gone").await {
        send(db, "ALTER TABLE cn_owners DROP COLUMN snd").await;
        let row = Owner::find(1).on(db).await.unwrap();
        assert_eq!(
            (*row.id.get(), row.fst.as_deref(), row.snd),
            (1, Some("of"), None)
        );
        send(db, "ALTER TABLE cn_pets DROP COLUMN owner_id").await;
        let error = Pet::query().first().on(db).await.unwrap_err();
        assert!(
            matches!(&error, Error::Decode { column, .. } if column == "owner_id"),
            "{error:?}"
        );
    }
}
