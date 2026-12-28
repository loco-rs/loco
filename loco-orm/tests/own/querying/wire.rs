//! Records in Rails' formats: `MessagePack` keeps the loaded relations, YAML the changes and the new record.
use loco_orm::msgpack::wire::{MessagePackRecord, RailsYaml};
use loco_orm::raw::WithValues;
use loco_orm::write::tracked::Tracked;
use loco_orm::{Error, NewRow};

use super::*;

#[model(table_name = "own_wire_authors", wire)]
#[has_many(books: Book, foreign_key = author_id)]
#[has_many(loose_books: Book, foreign_key = author_id)]
#[has_one(profile: Profile, foreign_key = author_id)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model(table_name = "own_wire_books", wire)]
#[belongs_to(author: Author)]
#[has_many(notes: Note, foreign_key = book_id)]
pub struct Book {
    pub id: Id<Book>,
    pub author_id: Id<Author>,
    pub title: String,
    pub done: Option<bool>,
}

#[model(table_name = "own_wire_profiles", wire)]
#[belongs_to(author: Author)]
pub struct Profile {
    pub id: Id<Profile>,
    pub author_id: Id<Author>,
}

#[model(table_name = "own_wire_notes", wire)]
#[belongs_to(book: Book)]
pub struct Note {
    pub id: Id<Note>,
    pub book_id: Id<Book>,
}

async fn library(name: &str) -> Vec<Db> {
    let mut out = Vec::new();
    for options in targets(name).await {
        let db = Db::connect_with(options).await.unwrap();
        for sql in [
            "CREATE TABLE own_wire_authors (id bigint PRIMARY KEY, name text NOT NULL)",
            "CREATE TABLE own_wire_books (id bigint PRIMARY KEY, author_id bigint NOT NULL, title text NOT NULL, done boolean)",
            "CREATE TABLE own_wire_profiles (id bigint PRIMARY KEY, author_id bigint NOT NULL)",
            "CREATE TABLE own_wire_notes (id bigint PRIMARY KEY, book_id bigint NOT NULL)",
            "INSERT INTO own_wire_authors VALUES (1, 'Ann'), (2, 'Bob')",
            "INSERT INTO own_wire_profiles VALUES (1, 1)",
            "INSERT INTO own_wire_notes VALUES (1, 1), (2, 1)",
        ] {
            run(&db, sql).await;
        }
        for id in 1..=20 {
            let sql = format!("INSERT INTO own_wire_books VALUES ({id}, 1, 'b{id}', NULL)");
            run(&db, &sql).await;
        }
        out.push(db);
    }
    out
}

#[tokio::test]
async fn message_pack_keeps_the_loaded_relations() {
    for db in library("own_qb_wire").await {
        let query = Author::query()
            .includes(Author::books.includes(Book::notes))
            .includes(Author::profile)
            .order(Author::id.asc());
        let rows = query.all().on(&db).await.unwrap();
        assert_eq!(rows[0].books().len(), 20);
        for row in &rows {
            let bytes = MessagePackRecord::dump(row).unwrap();
            let mut read = [row.clone()];
            read[0] = MessagePackRecord::load(&bytes).unwrap();
            assert_eq!(format!("{:?}", read[0]), format!("{row:?}"));
            assert_eq!(*read[0], **row);
            assert_eq!(read[0].profile().is_some(), row.profile().is_some());
            // The record alone is in there too.
            assert_eq!(MessagePackRecord::load::<Author>(&bytes).unwrap(), **row);
        }
        assert_eq!(rows[0].books()[0].notes().len(), 2);

        // A `belongs_to`, the inverse a `has_many` seeds, a joined relation and a count.
        let book = Book::query()
            .includes(Book::author)
            .first()
            .on(&db)
            .await
            .unwrap()
            .unwrap();
        let mut read = [book.clone()];
        read[0] = MessagePackRecord::load(&MessagePackRecord::dump(&book).unwrap()).unwrap();
        assert_eq!(read[0].author(), book.author());
        let joined = Author::query()
            .eager_load(Author::loose_books)
            .all()
            .on(&db)
            .await
            .unwrap();
        let mut read = joined.clone();
        for (read, row) in read.iter_mut().zip(&joined) {
            *read = MessagePackRecord::load(&MessagePackRecord::dump(row).unwrap()).unwrap();
        }
        assert_eq!(format!("{read:?}"), format!("{joined:?}"));

        // What was not loaded cannot be read back.
        let alone = MessagePackRecord::dump(&*rows[0]).unwrap();
        read.truncate(1);
        let missing = MessagePackRecord::load(&alone).map(|row| read[0] = row);
        assert!(matches!(missing, Err(Error::Decode { .. })), "{missing:?}");
        let cut = MessagePackRecord::dump(&rows[0]).unwrap();
        for at in 0..cut.len() {
            assert!(MessagePackRecord::load::<Author>(&cut[..at]).is_err());
        }
        db.close().await;
    }
}

/// `test_yaml_encoding_keeps_mutations`.
#[tokio::test]
async fn yaml_keeps_the_changes_of_a_record() {
    for db in library("own_qb_yaml").await {
        let mut book = Tracked::new(Book::find(1).on(&db).await.unwrap());
        assert_eq!(
            RailsYaml::dump_tracked(&book).unwrap(),
            RailsYaml::dump(&*book).unwrap()
        );
        book.title = "it's new".to_owned();
        book.set(Book::done, Some(true));
        let text = RailsYaml::dump_tracked(&book).unwrap();
        assert!(text.contains("ActiveModel::Attribute::FromUser\n  name: title\n  value_before_type_cast: 'it''s new'\n  original_attribute: !ruby/object:ActiveModel::Attribute::FromDatabase\n    name: title\n    value_before_type_cast: b1\n"), "{text}");
        let read = RailsYaml::load_tracked::<Book>(&text).unwrap();
        assert_eq!(read.changes(), book.changes());
        assert_eq!(read.changed_names(), ["title", "done"]);
        assert_eq!(*read, *book);
        assert_eq!(read.original(), book.original());
        // The plain reader takes the record as it is now.
        assert_eq!(RailsYaml::load::<Book>(&text).unwrap(), *book);
        db.close().await;
    }
}

/// `test_new_records_remain_new_after_round_trip`.
#[tokio::test]
async fn yaml_keeps_a_new_record_new() {
    for db in library("own_qb_yaml_new").await {
        let new = Book::new()
            .set(Book::title, "draft")
            .unsaved(&db)
            .await
            .unwrap();
        let text = RailsYaml::dump_unsaved(&new).unwrap();
        assert!(text.contains("\nnew_record: true\n"), "{text}");
        let read = RailsYaml::load_unsaved::<Book>(&text).unwrap();
        assert_eq!(read.attributes(), new.attributes());
        assert_eq!(read.inspect(), new.inspect());
        assert!(RailsYaml::load_tracked::<Book>(&text).is_err());
        let stored = RailsYaml::dump(&Book::find(1).on(&db).await.unwrap()).unwrap();
        assert!(RailsYaml::load_unsaved::<Book>(&stored).is_err());
        db.close().await;
    }
}

#[tokio::test]
async fn a_new_record_stays_one_in_message_pack() {
    for db in library("own_qb_wire_new").await {
        let draft = Book::new()
            .set(Book::title, "two\nlines")
            .unsaved(&db)
            .await
            .unwrap();
        let bytes = MessagePackRecord::dump_unsaved(&draft).unwrap();
        let read = MessagePackRecord::load_unsaved::<Book>(&bytes).unwrap();
        assert_eq!(read.attributes(), draft.attributes());
        assert!(MessagePackRecord::load::<Book>(&bytes).is_err());
        let stored = Book::find(1).on(&db).await.unwrap();
        let bytes = MessagePackRecord::dump(&stored).unwrap();
        assert!(MessagePackRecord::load_unsaved::<Book>(&bytes).is_err());
    }
}

#[derive(Debug, Clone, PartialEq, Row, serde::Serialize, serde::Deserialize)]
struct Counted {
    books: i64,
    longest: Option<String>,
}

#[tokio::test]
async fn yaml_holds_what_a_query_selected() {
    for db in library("own_qb_wire_selected").await {
        let rows = Author::query()
            .order(Author::id.asc())
            .all()
            .on(&db)
            .await
            .unwrap();
        let text = RailsYaml::dump_list(&rows).unwrap();
        assert!(text.starts_with("---\n- !ruby/object:Author\n  concise_attributes:\n  - "));
        assert_eq!(RailsYaml::load_list::<Author>(&text).unwrap(), rows);
        let none: [Author; 0] = [];
        assert_eq!(
            RailsYaml::load_list::<Author>(&RailsYaml::dump_list(&none).unwrap()).unwrap(),
            none
        );

        let titles = Book::query()
            .order(Book::id.asc())
            .select_partial((Book::title, Book::done));
        let book = titles.first().on(&db).await.unwrap().unwrap();
        let read =
            RailsYaml::load_partial::<Book>(&RailsYaml::dump_partial(&book).unwrap()).unwrap();
        assert_eq!(read.attribute_names(), book.attribute_names());
        assert_eq!(read.get(Book::title).unwrap(), "b1");
        assert_eq!(read.get(Book::done).unwrap(), None);
        assert!(matches!(
            read.get(Book::author_id),
            Err(Error::MissingAttribute { .. })
        ));

        let counted: WithValues<Author, Counted> = raw::query(
            "SELECT a.*, count(b.id) AS books, max(b.title) AS longest FROM own_wire_authors a \
             JOIN own_wire_books b ON b.author_id = a.id GROUP BY a.id",
        )
        .one()
        .on(&db)
        .await
        .unwrap();
        let text = RailsYaml::dump_with_values(&counted).unwrap();
        let read: WithValues<Author, Counted> = RailsYaml::load_with_values(&text).unwrap();
        assert_eq!(read, counted);
        assert_eq!(read.values.books, 20);
    }
}

#[test]
fn yaml_keeps_every_text() {
    for text in [
        "one\ntwo: 'x'\t\\ \"y\"",
        "",
        " a ",
        "NULL",
        "Null",
        "~",
        "True",
        "FALSE",
        "0x1F",
        "0o17",
        ".inf",
        "1e3",
        "12",
        "- a",
        "---",
        "---\nomg: lol\n",
        "it's",
        "Yes",
        "y",
        "1_000",
        "2014-01-01",
        "plain text",
        "a\u{85}b",
        "a\u{7f}b",
        "a\u{2028}\u{feff}b\r\n",
        "\u{1f1fa} caf\u{e9}",
    ] {
        let author = Author {
            id: Id::new(1),
            name: text.to_owned(),
        };
        let read: Author = RailsYaml::load(&RailsYaml::dump(&author).unwrap()).unwrap();
        assert_eq!(read.name, text);
    }
}

#[model(table_name = "own_wire_files", wire)]
pub struct File {
    pub id: Id<File>,
    pub data: Vec<u8>,
}

#[test]
fn yaml_keeps_bytes() {
    for data in [&b"plain"[..], &[0xff, 0, 0x80, 10], &[]] {
        let file = File {
            id: Id::new(1),
            data: data.to_vec(),
        };
        let read: File = RailsYaml::load(&RailsYaml::dump(&file).unwrap()).unwrap();
        assert_eq!(read.data, data);
    }
}
