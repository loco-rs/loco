//! A fixture folder, which has no model, writes the keys the models read.
use loco_orm::fixtures::{identify, identify_uuid, FixtureFolder};
use loco_orm::prelude::*;
use loco_orm::Dialect;

use super::common::dbs;
use super::run;

#[model(table_name = "shelf_books")]
#[belongs_to(mark: ShelfMark)]
#[has_and_belongs_to_many(tags: ShelfTag, join_table = "shelf_links", foreign_key = "book_id", association_foreign_key = "tag_id")]
#[has_and_belongs_to_many(marks: ShelfMark, join_table = "shelf_stamps", foreign_key = "book_id", association_foreign_key = "mark_id")]
pub struct ShelfBook {
    pub id: Id<ShelfBook, Uuid>,
    pub mark_id: Option<Id<ShelfMark, String>>,
}

#[model(table_name = "shelf_tags")]
pub struct ShelfTag {
    pub id: Id<ShelfTag, Uuid>,
}

#[model(table_name = "shelf_marks")]
pub struct ShelfMark {
    pub id: Id<ShelfMark, String>,
}

#[model(table_name = "shelf_notes")]
#[belongs_to(shelf_tag: ShelfTag)]
pub struct ShelfNote {
    pub id: Id<ShelfNote>,
    pub shelf_tag_id: Id<ShelfTag, Uuid>,
}

/// The files of `folder`, each a table, read.
fn folder(name: &str, files: &[(&str, &str)]) -> FixtureFolder {
    let dir = std::env::temp_dir().join(format!("own_folder_{name}_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (table, yaml) in files {
        std::fs::write(dir.join(format!("{table}.yml")), yaml).unwrap();
    }
    let folder = FixtureFolder::read(&dir);
    std::fs::remove_dir_all(&dir).unwrap();
    folder.unwrap()
}

/// The tables as a migration makes them, with their foreign keys or without.
async fn tables(db: &Db, keys: bool) {
    let (uuid, serial) = match db.dialect() {
        Dialect::Postgres => ("uuid", "bigserial"),
        _ => ("char(36)", "integer"),
    };
    let to = |table: &str| {
        if keys {
            format!("REFERENCES {table}")
        } else {
            String::new()
        }
    };
    for table in [
        "shelf_links",
        "shelf_stamps",
        "shelf_notes",
        "shelf_books",
        "shelf_tags",
        "shelf_marks",
    ] {
        run(db, &format!("DROP TABLE IF EXISTS {table}")).await;
    }
    for sql in [
        "CREATE TABLE shelf_marks (id varchar PRIMARY KEY)".to_owned(),
        format!("CREATE TABLE shelf_tags (id {uuid} PRIMARY KEY)"),
        format!("CREATE TABLE shelf_books (id {uuid} PRIMARY KEY, mark_id varchar {})", to("shelf_marks")),
        format!(
            "CREATE TABLE shelf_links (book_id {uuid} {}, tag_id {uuid} {}, created_at timestamp NOT NULL)",
            to("shelf_books"),
            to("shelf_tags")
        ),
        format!(
            "CREATE TABLE shelf_stamps (book_id {uuid} {}, mark_id varchar {})",
            to("shelf_books"),
            to("shelf_marks")
        ),
        format!(
            "CREATE TABLE shelf_notes (id {serial} PRIMARY KEY, shelf_tag_id {uuid} {}, \
             shelf_mark_id varchar, thing_id varchar, thing_type varchar)",
            to("shelf_tags")
        ),
    ] {
        run(db, &sql).await;
    }
}

async fn texts(db: &Db, sql: &str) -> Vec<String> {
    let rows = loco_orm::raw::query::<(String,)>(sql).all().on(db).await;
    rows.unwrap().into_iter().map(|(text,)| text).collect()
}

const TAGS: (&str, &str) = ("shelf_tags", "rust: {}\norm: {}\n");
const MARKS: (&str, &str) = ("shelf_marks", "bold: {}\nthin: { id: mine }\n");

#[tokio::test]
async fn a_folder_writes_the_keys_its_models_read() {
    for db in dbs("own_folder_keys").await {
        let db = &db;
        tables(db, true).await;
        let set = folder(
            "keys",
            &[
                TAGS,
                MARKS,
                (
                    "shelf_books",
                    "one: { mark: bold, shelf_tags: [rust, orm], shelf_marks: bold }\n\
                     two: { id: 7F87B86E-FAC4-5DF8-9899-4878BFF0D6C0, shelf_tags: orm }\n",
                ),
                ("shelf_notes", "a: { shelf_tag: rust }\n"),
            ],
        );
        // Twice: the rows of the join tables are replaced too.
        for _ in 0..2 {
            assert_eq!(set.load().on(db).await.unwrap(), 11);
        }
        let bold = identify("bold").to_string();
        let one = ShelfBook::find(Id::new(identify_uuid("one")))
            .on(db)
            .await
            .unwrap();
        assert_eq!(one.mark_id.as_ref().unwrap().to_string(), bold);
        let mark = one.related(ShelfBook::mark).all().on(db).await.unwrap();
        assert_eq!(mark.len(), 1);
        let marks = one.related(ShelfBook::marks).all().on(db).await.unwrap();
        assert_eq!(marks, mark);
        assert_eq!(
            one.related(ShelfBook::tags)
                .all()
                .on(db)
                .await
                .unwrap()
                .len(),
            2
        );

        // By label, the key as the model has it.
        let two: ShelfBook = set.get("two").on(db).await.unwrap();
        let tags = two.related(ShelfBook::tags).all().on(db).await.unwrap();
        let orm: ShelfTag = set.get("orm").on(db).await.unwrap();
        assert_eq!(tags, [orm]);
        let thin: ShelfMark = set.get("thin").on(db).await.unwrap();
        assert_eq!(thin.id.to_string(), "mine");
        let found: ShelfMark = set.get("bold").on(db).await.unwrap();
        assert_eq!(found.id.to_string(), bold);
        let note: ShelfNote = set.get("a").on(db).await.unwrap();
        assert_eq!(note.shelf_tag_id, Id::new(identify_uuid("rust")));
    }
}

/// With no foreign key a uuid column still says what it holds, and a text is asked of the table
/// its name or its type means.
#[tokio::test]
async fn a_folder_without_foreign_keys_takes_the_type_of_the_table() {
    for db in dbs("own_folder_plain").await {
        let db = &db;
        tables(db, false).await;
        let notes = "a: { shelf_tag: rust, shelf_mark: bold, thing: rust (ShelfTag) }\n";
        let set = folder("plain", &[TAGS, MARKS, ("shelf_notes", notes)]);
        set.load().on(db).await.unwrap();
        let note: ShelfNote = set.get("a").on(db).await.unwrap();
        let tag = note
            .related(ShelfNote::shelf_tag)
            .all()
            .on(db)
            .await
            .unwrap();
        assert_eq!(tag.len(), 1);
        let read = "SELECT shelf_mark_id || ' ' || thing_id FROM shelf_notes";
        let want = format!("{} {}", identify("bold"), identify_uuid("rust"));
        assert_eq!(texts(db, read).await, [want]);
    }
}

#[tokio::test]
async fn a_folder_refuses_a_key_the_schema_does_not_decide() {
    for db in dbs("own_folder_refused").await {
        let db = &db;
        let sqlite = db.dialect() == Dialect::Sqlite;
        tables(db, false).await;
        let (blob, uuid) = if sqlite {
            ("blob", "char(36)")
        } else {
            ("bytea", "uuid")
        };
        for sql in [
            format!("CREATE TABLE blobs (id {blob} PRIMARY KEY)"),
            "CREATE TABLE unsure (id varchar(36) PRIMARY KEY)".to_owned(),
            "CREATE TABLE coded (id bigint PRIMARY KEY, code bigint UNIQUE)".to_owned(),
            "CREATE TABLE users_of_code (id bigint PRIMARY KEY, coded_id bigint REFERENCES coded (code))".to_owned(),
            format!(
                "CREATE TABLE pairs (id {uuid} NOT NULL PRIMARY KEY, blob_id bigint, \
                 coded_id bigint REFERENCES coded, tag_id {uuid} REFERENCES shelf_tags)"
            ),
        ] {
            run(db, &sql).await;
        }
        run(db, "INSERT INTO shelf_marks (id) VALUES ('kept')").await;
        for (files, says) in [
            (vec![("blobs", "a: {}\n")], "give the row its `id`"),
            (
                vec![("shelf_notes", "a: { thing: rust (Nothing) }\n")],
                "no table `nothings` says what its keys are: write the column `thing_id` itself",
            ),
            (
                vec![MARKS, ("shelf_notes", "a: { shelf_mark: thin }\n")],
                "`shelf_mark: thin` does not find the shelf_marks row `thin`",
            ),
            (
                vec![("users_of_code", "a: { coded: b }\n")],
                "`coded.code`, which is not the primary key",
            ),
            (
                vec![MARKS, ("shelf_books", "one: { shelf_marks: [bold] }\n")],
                "write the rows of the join table in a file of its own",
            ),
            (
                vec![TAGS, ("coded", "a: { shelf_tags: [rust] }\n")],
                "a row of `pairs` needs its `id`",
            ),
            (
                vec![TAGS, ("coded", "a: { shelf_tags: [rest] }\n")],
                "names no row",
            ),
        ] {
            let error = folder("refused", &files)
                .load()
                .on(db)
                .await
                .unwrap_err()
                .to_string();
            assert!(error.contains(says), "{error}");
            assert_eq!(texts(db, "SELECT id FROM shelf_marks").await, ["kept"]);
        }
        // Two tables between the two.
        let second = format!(
            "CREATE TABLE seconds (coded_id bigint REFERENCES coded, \
             tag_id {uuid} REFERENCES shelf_tags)"
        );
        run(db, &second).await;
        let set = folder("two", &[TAGS, ("coded", "a: { shelf_tags: [rust] }\n")]);
        let error = set.load().on(db).await.unwrap_err().to_string();
        assert!(error.contains("it needs one table with"), "{error}");
        let unsure = folder("unsure", &[("unsure", "a: {}\n")])
            .load()
            .on(db)
            .await;
        if sqlite {
            let error = unsure.unwrap_err().to_string();
            assert!(error.contains("`unsure` is a varchar(36)"), "{error}");
        } else {
            unsure.unwrap();
            assert_eq!(
                texts(db, "SELECT id FROM unsure").await,
                [identify("a").to_string()]
            );
        }
    }
}
