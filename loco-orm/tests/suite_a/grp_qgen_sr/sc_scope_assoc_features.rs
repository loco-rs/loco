//! Unit SC: a target's `default_scope` read through associations, as Rails reads it. The
//! association reader, `joins`, `left_joins`, `includes`, `preload` and `eager_load` all carry
//! the target's default scope; `Model::unscoped` on the owner leaves it on the association; the
//! `*_unscoped` forms are Rails' `Target.unscoped { owner.assoc }`.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table_name = "ssa_shelves", default_scope = open_shelves)]
#[has_many(books: Book, foreign_key = shelf_id)]
#[has_many(shelvings: Shelving, foreign_key = shelf_id)]
#[has_many(tagged: Tag, through = shelvings, source = tag)]
pub struct Shelf {
    pub id: Id<Shelf>,
    pub open: bool,
}

fn open_shelves(q: Query<Shelf>) -> Query<Shelf> {
    q.filter(Shelf::open.eq(true))
}

/// `default_scope { where(lent: false) }`.
#[model(table_name = "ssa_books", default_scope = on_hand)]
#[belongs_to(shelf: Shelf, foreign_key = shelf_id)]
pub struct Book {
    pub id: Id<Book>,
    pub shelf_id: Id<Shelf>,
    pub lent: bool,
}

fn on_hand(q: Query<Book>) -> Query<Book> {
    q.filter(Book::lent.eq(false))
}

/// The join model of `has_many :tagged, through: :shelvings`, with its own default scope.
#[model(table_name = "ssa_shelvings", default_scope = live_shelvings)]
#[belongs_to(tag: Tag, foreign_key = tag_id)]
pub struct Shelving {
    pub id: Id<Shelving>,
    pub shelf_id: Id<Shelf>,
    pub tag_id: Id<Tag>,
    pub live: bool,
}

fn live_shelvings(q: Query<Shelving>) -> Query<Shelving> {
    q.filter(Shelving::live.eq(true))
}

#[model(table_name = "ssa_tags", default_scope = shown_tags)]
pub struct Tag {
    pub id: Id<Tag>,
    pub shown: bool,
}

fn shown_tags(q: Query<Tag>) -> Query<Tag> {
    q.filter(Tag::shown.eq(true))
}

const SQLITE_DDL: [&str; 4] = [
    "CREATE TABLE ssa_shelves (id INTEGER PRIMARY KEY AUTOINCREMENT, open BOOLEAN NOT NULL)",
    "CREATE TABLE ssa_books (id INTEGER PRIMARY KEY AUTOINCREMENT, shelf_id INTEGER NOT NULL, lent BOOLEAN NOT NULL)",
    "CREATE TABLE ssa_shelvings (id INTEGER PRIMARY KEY AUTOINCREMENT, shelf_id INTEGER NOT NULL, tag_id INTEGER NOT NULL, live BOOLEAN NOT NULL)",
    "CREATE TABLE ssa_tags (id INTEGER PRIMARY KEY AUTOINCREMENT, shown BOOLEAN NOT NULL)",
];

const POSTGRES_DDL: [&str; 8] = [
    "DROP TABLE IF EXISTS ssa_shelves",
    "DROP TABLE IF EXISTS ssa_books",
    "DROP TABLE IF EXISTS ssa_shelvings",
    "DROP TABLE IF EXISTS ssa_tags",
    "CREATE TABLE ssa_shelves (id bigserial PRIMARY KEY, open boolean NOT NULL)",
    "CREATE TABLE ssa_books (id bigserial PRIMARY KEY, shelf_id bigint NOT NULL, lent boolean NOT NULL)",
    "CREATE TABLE ssa_shelvings (id bigserial PRIMARY KEY, shelf_id bigint NOT NULL, tag_id bigint NOT NULL, live boolean NOT NULL)",
    "CREATE TABLE ssa_tags (id bigserial PRIMARY KEY, shown boolean NOT NULL)",
];

const ON_BOOKS: &str =
    r#"JOIN "ssa_books" ON "ssa_books"."shelf_id" = "ssa_shelves"."id" AND "ssa_books"."lent" = "#;

fn sql(dialect: Dialect, query: Result<String>) -> String {
    let sql = query.unwrap();
    // One spelling for both dialects' placeholders.
    let mut out = String::with_capacity(sql.len());
    let mut chars = sql.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '$' && dialect == Dialect::Postgres {
            while chars.peek().is_some_and(char::is_ascii_digit) {
                chars.next();
            }
            out.push('?');
        } else {
            out.push(c);
        }
    }
    out
}

#[test]
fn the_association_reader_carries_the_target_default_scope() {
    let shelf = Shelf {
        id: Id::new(1),
        open: true,
    };
    let book = Book {
        id: Id::new(1),
        shelf_id: Id::new(1),
        lent: false,
    };
    for d in [Dialect::Sqlite, Dialect::Postgres] {
        // `has_many`: the target's scope, then the owner's key.
        assert!(sql(d, shelf.related(Shelf::books).to_sql(d))
            .ends_with(r#" WHERE "ssa_books"."lent" = ? AND "ssa_books"."shelf_id" = ?"#));
        // `Book.unscoped { shelf.books }`: the key alone.
        assert!(sql(d, shelf.related_unscoped(Shelf::books).to_sql(d))
            .ends_with(r#" WHERE "ssa_books"."shelf_id" = ?"#));
        // `belongs_to`: the owner's own default scope.
        assert!(sql(d, book.related(Book::shelf).to_sql(d))
            .ends_with(r#" WHERE "ssa_shelves"."open" = ? AND "ssa_shelves"."id" = ?"#));
        // `has_many :through`: the target's and the join model's scopes.
        let through = sql(d, shelf.related(Shelf::tagged).to_sql(d));
        for term in [r#""ssa_shelvings"."live" = ?"#, r#""ssa_tags"."shown" = ?"#] {
            assert!(through.contains(term), "{d:?}: {through}");
        }
    }
}

#[test]
fn joins_put_the_target_default_scope_in_the_on_clause() {
    for d in [Dialect::Sqlite, Dialect::Postgres] {
        let inner = sql(d, Shelf::query().joins(Shelf::books).to_sql(d));
        assert!(
            inner.contains(&format!("INNER {ON_BOOKS}?")),
            "{d:?}: {inner}"
        );
        assert!(
            inner.ends_with(r#" WHERE "ssa_shelves"."open" = ?"#),
            "{d:?}: {inner}"
        );
        let outer = sql(d, Shelf::query().left_joins(Shelf::books).to_sql(d));
        assert!(
            outer.contains(&format!("LEFT OUTER {ON_BOOKS}?")),
            "{d:?}: {outer}"
        );
        let eager = sql(d, Shelf::query().eager_load(Shelf::books).to_sql(d));
        assert!(
            eager.contains(&format!("LEFT OUTER {ON_BOOKS}?")),
            "{d:?}: {eager}"
        );
        // `Shelf.unscoped.eager_load(:books)`: the owner's scope goes, the target's stays.
        let owner = sql(d, Shelf::unscoped().eager_load(Shelf::books).to_sql(d));
        assert!(owner.ends_with(&format!("{ON_BOOKS}?")), "{d:?}: {owner}");
        // `Book.unscoped { Shelf.eager_load(:books) }`: the target's goes, the owner's stays.
        let target = sql(
            d,
            Shelf::query().eager_load(Shelf::books.unscoped()).to_sql(d),
        );
        assert!(!target.contains(r#""lent" = "#), "{d:?}: {target}");
        assert!(
            target.ends_with(r#" WHERE "ssa_shelves"."open" = ?"#),
            "{d:?}: {target}"
        );
        let through = sql(d, Shelf::query().joins(Shelf::tagged).to_sql(d));
        for on in [
            r#""ssa_shelvings"."shelf_id" = "ssa_shelves"."id" AND "ssa_shelvings"."live" = ?"#,
            r#""ssa_tags"."id" = "ssa_shelvings"."tag_id" AND "ssa_tags"."shown" = ?"#,
        ] {
            assert!(through.contains(on), "{d:?}: {through}");
        }
    }
}

/// How many books each loaded shelf carries.
macro_rules! counts {
    ($shelves:expr) => {
        $shelves.iter().map(|s| s.books().len()).collect::<Vec<_>>()
    };
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let open = Shelf::unscoped()
        .create(Shelf::new().set(Shelf::open, true))
        .on(db)
        .await?;
    let closed = Shelf::unscoped()
        .create(Shelf::new().set(Shelf::open, false))
        .on(db)
        .await?;
    for (shelf, lent) in [(open.id, false), (open.id, true), (closed.id, false)] {
        Book::unscoped()
            .create(Book::new().set(Book::shelf_id, shelf).set(Book::lent, lent))
            .on(db)
            .await?;
    }
    let mut tags = Vec::new();
    for shown in [true, false, true] {
        tags.push(
            Tag::unscoped()
                .create(Tag::new().set(Tag::shown, shown))
                .on(db)
                .await?
                .id,
        );
    }
    for (tag, live) in [(tags[0], true), (tags[1], true), (tags[2], false)] {
        Shelving::unscoped()
            .create(
                Shelving::new()
                    .set(Shelving::shelf_id, open.id)
                    .set(Shelving::tag_id, tag)
                    .set(Shelving::live, live),
            )
            .on(db)
            .await?;
    }

    assert_eq!(open.related(Shelf::books).all().on(db).await?.len(), 1);
    assert_eq!(
        open.related_unscoped(Shelf::books)
            .all()
            .on(db)
            .await?
            .len(),
        2
    );
    // The join model's default scope holds under `Tag.unscoped { shelf.tagged }`.
    assert_eq!(open.related(Shelf::tagged).all().on(db).await?.len(), 1);
    assert_eq!(
        open.related_unscoped(Shelf::tagged)
            .all()
            .on(db)
            .await?
            .len(),
        2
    );

    let by_id = |q: Query<Shelf>| q.order(Shelf::id.asc());
    let included = by_id(Shelf::query())
        .includes(Shelf::books)
        .all()
        .on(db)
        .await?;
    assert_eq!(counts!(included), vec![1]);
    // `Shelf.unscoped.includes(:books)`: every shelf, each with its on-hand books.
    let all = by_id(Shelf::unscoped())
        .includes(Shelf::books)
        .all()
        .on(db)
        .await?;
    assert_eq!(counts!(all), vec![1, 1]);
    let preloaded = by_id(Shelf::unscoped())
        .preload(Shelf::books)
        .all()
        .on(db)
        .await?;
    assert_eq!(counts!(preloaded), vec![1, 1]);
    let joined = by_id(Shelf::unscoped())
        .eager_load(Shelf::books)
        .all()
        .on(db)
        .await?;
    assert_eq!(counts!(joined), vec![1, 1]);
    // `Book.unscoped { Shelf.unscoped.includes(:books).to_a }`.
    let every = by_id(Shelf::unscoped())
        .includes(Shelf::books.unscoped())
        .all()
        .on(db)
        .await?;
    assert_eq!(counts!(every), vec![2, 1]);
    let every = by_id(Shelf::unscoped())
        .eager_load(Shelf::books.unscoped())
        .all()
        .on(db)
        .await?;
    assert_eq!(counts!(every), vec![2, 1]);

    assert_eq!(
        Shelf::unscoped().joins(Shelf::books).count().on(db).await?,
        2
    );
    assert_eq!(
        Shelf::unscoped()
            .join_unscoped(Shelf::books)
            .count()
            .on(db)
            .await?,
        3
    );
    assert_eq!(Shelf::query().joins(Shelf::tagged).count().on(db).await?, 1);
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("sc_scope_assoc_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await
}
