//! What a `has_many` with no `dependent` writes when children leave it: Rails' `update_all`, not a save of each child.
use super::*;

#[model(table_name = "lv_shelves")]
#[has_many(books: Book, foreign_key = shelf_id)]
#[has_many(sold: Book, foreign_key = shelf_id, dependent = delete_all)]
#[has_many(good: Book, foreign_key = shelf_id, scope = |q| q.filter(Book::score.gt(1)))]
pub struct Shelf {
    pub id: Id<Shelf>,
    pub books_count: i64,
    #[lock_version]
    pub lock_version: i64,
    pub updated_at: Timestamp,
}

#[model(table_name = "lv_books", callbacks)]
#[belongs_to(shelf: Shelf, optional, touch, counter_cache = books_count)]
pub struct Book {
    pub id: Id<Book>,
    pub shelf_id: Option<Id<Shelf>>,
    pub score: i64,
    #[lock_version]
    pub lock_version: i64,
    pub updated_at: Timestamp,
}

impl Callbacks for Book {
    fn callbacks(chain: &mut loco_orm::write::callbacks::Chain<Self>) {
        chain.before_save(|draft| {
            draft.set(Self::score, 99);
            Ok(())
        });
    }
}

#[model(table_name = "lv_readers")]
#[has_many(readings: Reading, foreign_key = reader_id)]
#[has_many(titles: Title, through = readings, source = title, dependent = nullify)]
pub struct Reader {
    pub id: Id<Reader>,
}

#[model(table_name = "lv_titles")]
pub struct Title {
    pub id: Id<Title>,
    pub readings_count: i64,
}

#[model(table_name = "lv_readings")]
#[belongs_to(title: Title, optional, counter_cache = readings_count)]
pub struct Reading {
    pub id: Id<Reading>,
    pub reader_id: Id<Reader>,
    pub title_id: Option<Id<Title>>,
    pub updated_at: Timestamp,
}

async fn worlds(name: &str) -> Vec<Db> {
    let mut out = Vec::new();
    for options in targets(name).await {
        let db = Db::connect_with(options).await.unwrap();
        let time = match db.dialect() {
            loco_orm::Dialect::Postgres => "timestamptz",
            _ => "text",
        };
        for sql in [
            format!("CREATE TABLE lv_shelves (id bigint PRIMARY KEY, books_count bigint NOT NULL, lock_version bigint NOT NULL, updated_at {time} NOT NULL)"),
            format!("CREATE TABLE lv_books (id bigint PRIMARY KEY, shelf_id bigint, score bigint NOT NULL, lock_version bigint NOT NULL, updated_at {time} NOT NULL)"),
            "INSERT INTO lv_shelves VALUES (1, 3, 0, '2020-01-01 00:00:00Z')".to_owned(),
            "INSERT INTO lv_books VALUES (1, 1, 1, 0, '2020-01-01 00:00:00Z'), (2, 1, 2, 0, '2020-01-01 00:00:00Z'), (3, 1, 3, 0, '2020-01-01 00:00:00Z')".to_owned(),
            "CREATE TABLE lv_readers (id bigint PRIMARY KEY)".to_owned(),
            "CREATE TABLE lv_titles (id bigint PRIMARY KEY, readings_count bigint NOT NULL)".to_owned(),
            format!("CREATE TABLE lv_readings (id bigint PRIMARY KEY, reader_id bigint NOT NULL, title_id bigint, updated_at {time} NOT NULL)"),
            "INSERT INTO lv_readers VALUES (1)".to_owned(),
            "INSERT INTO lv_titles VALUES (1, 1), (2, 1), (3, 1)".to_owned(),
            "INSERT INTO lv_readings VALUES (1, 1, 1, '2020-01-01 00:00:00Z'), (2, 1, 2, '2020-01-01 00:00:00Z'), (3, 1, 3, '2020-01-01 00:00:00Z')".to_owned(),
        ] {
            run(&db, &sql).await;
        }
        out.push(db);
    }
    out
}

/// The shelf's count and the state of each book, once no row's timestamp was seen to move.
async fn state(db: &Db) -> (i64, Vec<(Option<i64>, i64, i64)>) {
    let shelf = Shelf::find(1).on(db).await.unwrap();
    let books = Book::query().order(Book::id).all().on(db).await.unwrap();
    let old = |at: &Timestamp| at.to_string().starts_with("2020-01-01");
    assert!(old(&shelf.updated_at), "the owner was touched");
    assert!(
        books.iter().all(|b| old(&b.updated_at)),
        "a child was stamped"
    );
    let book = |b: &Book| {
        (
            b.shelf_id.as_ref().map(|id| *id.get()),
            b.score,
            b.lock_version,
        )
    };
    (shelf.books_count, books.iter().map(book).collect())
}

#[tokio::test]
async fn children_leave_by_one_plain_update() {
    for db in worlds("own_lv_delete").await {
        let shelf = Shelf::find(1).on(&db).await.unwrap();
        let books = Book::query().order(Book::id).all().on(&db).await.unwrap();
        let books_of = shelf.assoc(Shelf::books);
        assert_eq!(books_of.delete(&books[0]).on(&db).await.unwrap(), 1);
        let one = (2, vec![(None, 1, 1), (Some(1), 2, 0), (Some(1), 3, 0)]);
        assert_eq!(state(&db).await, one);
        // Not a member any more: nothing is written.
        assert_eq!(books_of.delete(&books[0]).on(&db).await.unwrap(), 0);
        assert_eq!(state(&db).await, one);
        books_of.replace(&books[1..2]).on(&db).await.unwrap();
        assert_eq!(
            state(&db).await,
            (1, vec![(None, 1, 1), (Some(1), 2, 0), (None, 3, 1)])
        );
        assert_eq!(books_of.delete_ids([2]).on(&db).await.unwrap(), 1);
        assert_eq!(
            state(&db).await,
            (0, vec![(None, 1, 1), (None, 2, 1), (None, 3, 1)])
        );
    }
}

#[tokio::test]
async fn a_scoped_collection_is_emptied_in_its_scope() {
    for db in worlds("own_lv_scoped").await {
        let shelf = Shelf::find(1).on(&db).await.unwrap();
        let good = shelf.assoc(Shelf::good);
        let gone = good.delete_all(Dependent::Nullify).on(&db).await.unwrap();
        assert_eq!(gone, 2);
        assert_eq!(
            state(&db).await,
            (1, vec![(Some(1), 1, 0), (None, 2, 1), (None, 3, 1)])
        );
    }
}

/// `dependent: :nullify` of a `through` clears the links by one `update_all` too, then the count each target keeps.
#[tokio::test]
async fn links_cleared_through_a_join_model_are_not_saved() {
    for db in worlds("own_lv_through").await {
        let reader = Reader::find(1).on(&db).await.unwrap();
        let titles = Title::query().order(Title::id).all().on(&db).await.unwrap();
        let state = async || {
            let links = Reading::query()
                .order(Reading::id)
                .all()
                .on(&db)
                .await
                .unwrap();
            assert!(links
                .iter()
                .all(|l| l.updated_at.to_string().starts_with("2020-01-01")));
            let links: Vec<_> = links
                .iter()
                .map(|l| l.title_id.as_ref().map(|id| *id.get()))
                .collect();
            let counts = Title::query()
                .order(Title::id)
                .pluck(Title::readings_count)
                .on(&db)
                .await
                .unwrap();
            (links, counts)
        };
        let of = reader.assoc(Reader::titles);
        of.replace(&titles[1..]).on(&db).await.unwrap();
        assert_eq!(state().await, (vec![None, Some(2), Some(3)], vec![0, 1, 1]));
        of.delete(&titles[1]).on(&db).await.unwrap();
        assert_eq!(state().await, (vec![None, None, Some(3)], vec![0, 0, 1]));
        of.clear().on(&db).await.unwrap();
        assert_eq!(state().await, (vec![None, None, None], vec![0, 0, 0]));
    }
}

/// `delete_all` is one `DELETE`, and the owner's count and lock version move once.
#[tokio::test]
async fn children_deleted_at_once_move_the_owner_once() {
    for db in worlds("own_lv_sold").await {
        let shelf = Shelf::find(1).on(&db).await.unwrap();
        let books = Book::query().order(Book::id).all().on(&db).await.unwrap();
        let sold = shelf.assoc(Shelf::sold);
        assert_eq!(sold.delete_many(&books[..2]).on(&db).await.unwrap(), 2);
        assert_eq!(state(&db).await, (1, vec![(Some(1), 3, 0)]));
        assert_eq!(Shelf::find(1).on(&db).await.unwrap().lock_version, 1);
        assert_eq!(sold.clear().on(&db).await.unwrap(), 1);
        assert_eq!(state(&db).await, (0, vec![]));
        assert_eq!(Shelf::find(1).on(&db).await.unwrap().lock_version, 2);
    }
}
