//! Integer-backed enums (unit EN, D191): `#[db_enum(int)]`, SPEC §2.4. A unit enum whose
//! discriminants are the stored integers (Rails `enum :last_read, { unread: 0, reading: 2, read: 3 }`)
//! encodes and decodes on both dialects, an unknown stored integer is `Error::Decode` naming the
//! value, filters, order and select type-check against the enum, and it can be an STI
//! discriminator. SQLite always, Postgres when `ORM_PG_URL` is set.
//! `docs/guide/querying.md` §93 is `guide_int_enum`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::types::DbIntEnum;
use loco_orm::Dialect;

/// Rails `Book.last_read`.
#[db_enum(int)]
pub enum LastRead {
    Unread = 0,
    Reading = 2,
    Read = 3,
}

#[db_enum(int)]
pub enum Sign {
    Below = -1,
    Zero = 0,
}

#[model(table_name = "d191_books")]
pub struct Book {
    pub id: Id<Book>,
    pub title: String,
    pub last_read: LastRead,
    pub before: Option<LastRead>,
}

/// An STI family whose discriminator is an integer.
#[db_enum(int)]
pub enum Kind {
    Plain = 0,
    Special = 5,
}

/// The members table with the integer undecoded.
#[model(table_name = "d191_members")]
pub struct RawMember {
    pub id: Id<RawMember>,
    pub kind: Option<i32>,
}

/// The same table with the integers undecoded: what is stored.
#[model(table_name = "d191_books")]
pub struct RawBook {
    pub id: Id<RawBook>,
    pub last_read: i32,
}

/// The tallies table with the integer undecoded.
#[model(table_name = "d191_tallies")]
pub struct RawTally {
    pub id: Id<RawTally>,
    pub sign: i32,
}

#[model(table_name = "d191_members", sti(column = kind))]
pub struct Member {
    pub id: Id<Member>,
    pub kind: Option<Kind>,
    pub name: String,
}

#[model(table_name = "d191_members", sti(column = kind, kinds = [Kind::Special]))]
pub struct Special {
    pub id: Id<Special>,
    pub kind: Kind,
    pub name: String,
}

#[model(table_name = "d191_tallies")]
pub struct Tally {
    pub id: Id<Tally>,
    pub sign: Sign,
}

/// A `bigint` column read as the enum (an `integer` is what an integer enum maps to).
#[model(table_name = "d191_bigs")]
pub struct BigBook {
    pub id: Id<BigBook>,
    pub last_read: LastRead,
}

const SQLITE_DDL: [&str; 4] = [
    "CREATE TABLE d191_books (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL, last_read INTEGER NOT NULL, before INTEGER)",
    "CREATE TABLE d191_members (id INTEGER PRIMARY KEY AUTOINCREMENT, kind INTEGER, name TEXT NOT NULL)",
    "CREATE TABLE d191_tallies (id INTEGER PRIMARY KEY AUTOINCREMENT, sign INTEGER NOT NULL)",
    "CREATE TABLE d191_bigs (id INTEGER PRIMARY KEY AUTOINCREMENT, last_read INTEGER NOT NULL)",
];
const POSTGRES_DDL: [&str; 8] = [
    "DROP TABLE IF EXISTS d191_books",
    "DROP TABLE IF EXISTS d191_members",
    "DROP TABLE IF EXISTS d191_tallies",
    "DROP TABLE IF EXISTS d191_bigs",
    "CREATE TABLE d191_tallies (id bigserial PRIMARY KEY, sign integer NOT NULL)",
    "CREATE TABLE d191_bigs (id bigserial PRIMARY KEY, last_read bigint NOT NULL)",
    "CREATE TABLE d191_books (id bigserial PRIMARY KEY, title text NOT NULL, last_read integer NOT NULL, before integer)",
    "CREATE TABLE d191_members (id bigserial PRIMARY KEY, kind integer, name text NOT NULL)",
];

#[test]
fn the_discriminants_are_the_stored_integers() {
    assert_eq!(<LastRead as DbIntEnum>::VALUES, &[0, 2, 3]);
    assert_eq!(LastRead::Reading.as_int(), 2);
    assert_eq!(LastRead::from_int(3), Some(LastRead::Read));
    assert_eq!(LastRead::from_int(1), None);
    assert_eq!(Sign::Below.as_int(), -1);
    assert_eq!(Sign::from_int(-1), Some(Sign::Below));
}

#[test]
fn filters_bind_the_integer() {
    use loco_orm::Value as Bound;
    let (sqlite, binds) = Book::filter(Book::last_read.eq(LastRead::Reading))
        .select(Book::id)
        .to_sql_with_binds(Dialect::Sqlite)
        .unwrap();
    assert_eq!(
        sqlite,
        r#"SELECT "d191_books"."id" FROM "d191_books" WHERE "d191_books"."last_read" = ?"#
    );
    assert_eq!(binds, [Bound::I32(2)]);
    let (postgres, binds) =
        Book::filter(Book::last_read.in_list([LastRead::Unread, LastRead::Read]))
            .select(Book::id)
            .order(Book::last_read.desc())
            .to_sql_with_binds(Dialect::Postgres)
            .unwrap();
    assert_eq!(
        postgres,
        r#"SELECT "d191_books"."id" FROM "d191_books" WHERE "d191_books"."last_read" IN ($1, $2) ORDER BY "d191_books"."last_read" DESC"#
    );
    assert_eq!(binds, [Bound::I32(0), Bound::I32(3)]);
}

#[test]
fn a_subtype_filters_on_its_integer_kind() {
    let sql = Special::query()
        .select(Special::id)
        .to_sql(Dialect::Sqlite)
        .unwrap();
    assert_eq!(
        sql,
        r#"SELECT "d191_members"."id" FROM "d191_members" WHERE "d191_members"."kind" = ?"#
    );
}

async fn guide_int_enum(db: &Db, dialect: Dialect) -> Result<()> {
    let unread = Book::new()
        .set(Book::title, "A")
        .set(Book::last_read, LastRead::Unread)
        .create()
        .on(db)
        .await?;
    let reading = Book::new()
        .set(Book::title, "B")
        .set(Book::last_read, LastRead::Reading)
        .set(Book::before, LastRead::Read)
        .create()
        .on(db)
        .await?;
    let read = Book::new()
        .set(Book::title, "C")
        .set(Book::last_read, LastRead::Read)
        .create()
        .on(db)
        .await?;

    // Round trip, and the integer that is stored.
    let found = Book::find(reading.id).on(db).await?;
    assert_eq!(found.last_read, LastRead::Reading);
    assert_eq!(found.before, Some(LastRead::Read));
    assert_eq!(Book::find(unread.id).on(db).await?.before, None);
    let read_back = |id: Id<Book>| async move {
        let row = RawBook::find(Id::new(*id.get())).on(db).await?;
        Ok::<i32, Error>(row.last_read)
    };
    assert_eq!(read_back(unread.id).await?, 0);
    assert_eq!(read_back(reading.id).await?, 2);
    assert_eq!(read_back(read.id).await?, 3);

    // Filters, order and select.
    let titles: Vec<String> = Book::filter(Book::last_read.eq(LastRead::Reading))
        .select(Book::title)
        .all()
        .on(db)
        .await?;
    assert_eq!(titles, ["B"]);
    let ordered: Vec<LastRead> = Book::query()
        .select(Book::last_read)
        .order(Book::last_read.desc())
        .all()
        .on(db)
        .await?;
    assert_eq!(
        ordered,
        [LastRead::Read, LastRead::Reading, LastRead::Unread]
    );
    let pairs: Vec<(String, LastRead)> = Book::query()
        .select((Book::title, Book::last_read))
        .order(Book::id)
        .all()
        .on(db)
        .await?;
    assert_eq!(
        pairs,
        [
            ("A".to_owned(), LastRead::Unread),
            ("B".to_owned(), LastRead::Reading),
            ("C".to_owned(), LastRead::Read)
        ]
    );
    let count = Book::filter(Book::last_read.in_list([LastRead::Unread, LastRead::Read]))
        .count()
        .on(db)
        .await?;
    assert_eq!(count, 2);

    // Update writes the integer.
    Book::find(unread.id)
        .on(db)
        .await?
        .change()
        .set(Book::last_read, LastRead::Read)
        .update()
        .on(db)
        .await?;
    assert_eq!(read_back(unread.id).await?, 3);

    // An unknown stored integer is a typed decode error that names it.
    let update = if dialect == Dialect::Sqlite {
        "UPDATE d191_books SET last_read = ? WHERE id = ?"
    } else {
        "UPDATE d191_books SET last_read = $1 WHERE id = $2"
    };
    raw::execute(update)
        .bind(7_i32)
        .bind(*read.id.get())
        .run()
        .on(db)
        .await?;
    match Book::find(read.id).on(db).await {
        Err(Error::Decode { message, .. }) => {
            assert_eq!(message, "`7` is not a value of `LastRead`");
        }
        other => panic!("expected a decode error, got {:?}", other.map(|b| b.title)),
    }
    match Book::query().select(Book::last_read).all().on(db).await {
        Err(Error::Decode { message, .. }) => {
            assert_eq!(message, "`7` is not a value of `LastRead`");
        }
        other => panic!("expected a decode error, got {other:?}"),
    }
    // The other rows still read when the bad one is filtered out.
    assert_eq!(
        Book::filter(Book::last_read.in_list([
            LastRead::Unread,
            LastRead::Reading,
            LastRead::Read
        ]))
        .count()
        .on(db)
        .await?,
        2
    );
    // An `Option` field reads a stored value that names no variant as `None`, as Rails reads
    // `nil` (D1876, superseding D191 for `Option` fields); the required field above keeps the
    // decode error because Rust has no nil to give it.
    raw::execute("INSERT INTO d191_books (title, last_read, \"before\") VALUES ('opt', 0, 9)")
        .run()
        .on(db)
        .await?;
    let opt = Book::filter(Book::title.eq("opt"))
        .first()
        .on(db)
        .await?
        .unwrap();
    assert_eq!((opt.last_read, opt.before), (LastRead::Unread, None));
    let before: Vec<Option<LastRead>> = Book::filter(Book::title.eq("opt"))
        .select(Book::before)
        .all()
        .on(db)
        .await?;
    assert_eq!(before, [None]);
    Ok(())
}

/// An integer discriminator: the subtype writes it and selects by it; a stored integer
/// outside the enum is a decode error.
async fn guide_int_sti(db: &Db) -> Result<()> {
    let special = Special::new()
        .set(Special::name, "S")
        .create()
        .on(db)
        .await?;
    assert_eq!(special.kind, Kind::Special);
    Member::new()
        .set(Member::name, "P")
        .set(Member::kind, Kind::Plain)
        .create()
        .on(db)
        .await?;
    assert_eq!(Special::query().count().on(db).await?, 1);
    assert_eq!(Member::query().count().on(db).await?, 2);
    let kinds: Vec<Option<Kind>> = Member::query()
        .select(Member::kind)
        .order(Member::id)
        .all()
        .on(db)
        .await?;
    assert_eq!(kinds, [Some(Kind::Special), Some(Kind::Plain)]);
    assert_eq!(
        RawMember::find(Id::new(*special.id.get()))
            .on(db)
            .await?
            .kind,
        Some(5)
    );
    raw::execute("INSERT INTO d191_members (kind, name) VALUES (9, 'X')")
        .run()
        .on(db)
        .await?;
    // The discriminator of an STI family stays strict even as an `Option` field: an unknown class
    // name is Rails' `SubclassNotFound`, not nil (D1876 reads other `Option` enums as `None`).
    match Member::query().order(Member::id).all().on(db).await {
        Err(Error::Decode { message, .. }) => {
            assert_eq!(message, "`9` is not a value of `Kind`");
        }
        other => panic!("expected a decode error, got {:?}", other.map(|m| m.len())),
    }
    assert_eq!(Special::query().count().on(db).await?, 1);
    Ok(())
}

/// A negative discriminant is stored as a negative integer and read back.
async fn guide_negative(db: &Db) -> Result<()> {
    let below = Tally::new()
        .set(Tally::sign, Sign::Below)
        .create()
        .on(db)
        .await?;
    Tally::new()
        .set(Tally::sign, Sign::Zero)
        .create()
        .on(db)
        .await?;
    assert_eq!(
        RawTally::find(Id::new(*below.id.get())).on(db).await?.sign,
        -1
    );
    assert_eq!(Tally::find(below.id).on(db).await?.sign, Sign::Below);
    let signs: Vec<Sign> = Tally::filter(Tally::sign.eq(Sign::Below))
        .select(Tally::sign)
        .all()
        .on(db)
        .await?;
    assert_eq!(signs, [Sign::Below]);
    Ok(())
}

/// The stored width is part of the contract: `integer`. SQLite stores every integer the
/// same way, so it reads; PostgreSQL refuses an `int8` column as an `i32` and says so (`Error::Decode`).
async fn guide_bigint(db: &Db, dialect: Dialect) -> Result<()> {
    raw::execute("INSERT INTO d191_bigs (last_read) VALUES (2)")
        .run()
        .on(db)
        .await?;
    let read = BigBook::query()
        .select(BigBook::last_read)
        .all()
        .on(db)
        .await;
    match (dialect, read) {
        (Dialect::Sqlite, Ok(values)) => assert_eq!(values, [LastRead::Reading]),
        (Dialect::Postgres, Err(Error::Decode { message, .. })) => assert_eq!(
            message,
            "error occurred while decoding column 0: mismatched types; Rust type \
             `core::option::Option<i32>` (as SQL type `INT4`) is not compatible with SQL type `INT8`"
        ),
        (_, other) => panic!("unexpected read of a bigint column: {other:?}"),
    }
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str], dialect: Dialect) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    guide_int_enum(db, dialect).await?;
    guide_int_sti(db).await?;
    guide_negative(db).await?;
    guide_bigint(db, dialect).await?;
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL, Dialect::Sqlite).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("d191_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL, Dialect::Postgres).await?;
    raw::execute("DROP TABLE d191_books").run().on(&db).await?;
    raw::execute("DROP TABLE d191_members")
        .run()
        .on(&db)
        .await?;
    raw::execute("DROP TABLE d191_tallies")
        .run()
        .on(&db)
        .await?;
    raw::execute("DROP TABLE d191_bigs").run().on(&db).await?;
    Ok(())
}
