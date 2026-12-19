//! Relations over a composite key (unit CR, D206): `foreign_key = (a, b)` on `belongs_to`,
//! `has_many` and `has_one` maps the foreign-key fields onto the target's (or the owner's)
//! composite key in key order, and `primary_key = (a, b)` names the owner fields a link reads
//! instead of its key. SQLite always, Postgres when `ORM_PG_URL` is set. `docs/guide/querying.md` §108 is `guide_composite_relations`.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;
use loco_orm::Graph;

/// Rails `Cpk::Purchase`: keyed by `(shop_id, id)`.
#[model(table_name = "cr_orders", primary_key = (shop_id, id))]
#[has_many(items: Item, foreign_key = (shop_id, order_id), dependent = nullify)]
#[has_many(nitems: NItem, foreign_key = (shop_id, order_id), inverse_of = order, nested(allow_destroy))]
#[has_one(receipt: Receipt, foreign_key = (shop_id, order_id))]
pub struct Purchase {
    pub shop_id: i32,
    pub id: i32,
    pub status: Option<String>,
}

/// A row with its own key and a nullable composite foreign key.
#[model(table_name = "cr_items")]
#[belongs_to(order: Purchase, foreign_key = (shop_id, order_id))]
pub struct Item {
    pub id: Id<Item>,
    pub shop_id: Option<i32>,
    pub order_id: Option<i32>,
    pub name: String,
}

/// A composite key whose second component the database generates (Rails `Cpk::Order.create(shop_id: 1)`).
#[model(table_name = "cr_gen", primary_key = (shop_id, id))]
pub struct Ticket {
    pub shop_id: i32,
    #[column(default)]
    pub id: i64,
    pub note: Option<String>,
}

/// A child written through nested attributes: both foreign-key columns must be present, and the
/// owner is handed to it before `valid?` (`inverse_of`).
#[model(table_name = "cr_nitems", params)]
#[belongs_to(order: Purchase, foreign_key = (shop_id, order_id), inverse_of = nitems)]
pub struct NItem {
    pub id: Id<NItem>,
    #[validate(presence)]
    pub shop_id: Option<i32>,
    #[validate(presence)]
    pub order_id: Option<i32>,
    pub name: String,
}

/// A row with a required composite foreign key.
#[model(table_name = "cr_receipts")]
#[belongs_to(order: Purchase, foreign_key = (shop_id, order_id))]
pub struct Receipt {
    pub id: Id<Receipt>,
    pub shop_id: i32,
    pub order_id: i32,
    pub total: i32,
}

/// `primary_key = (a, b)`: the owner's own columns, not its key.
#[model(table_name = "cr_notes")]
#[has_many(tags: Tag, foreign_key = (note_shop, note_code), primary_key = (shop, code))]
pub struct Note {
    pub id: Id<Note>,
    pub shop: i32,
    pub code: String,
}

#[model(table_name = "cr_tags")]
pub struct Tag {
    pub id: Id<Tag>,
    pub note_shop: i32,
    pub note_code: String,
    pub label: String,
}

const SQLITE_DDL: [&str; 6] = [
    "CREATE TABLE cr_gen (shop_id INTEGER NOT NULL, id INTEGER PRIMARY KEY AUTOINCREMENT, note TEXT)",
    "CREATE TABLE cr_nitems (id INTEGER PRIMARY KEY AUTOINCREMENT, shop_id INTEGER, order_id INTEGER, name TEXT NOT NULL)",
    "CREATE TABLE cr_orders (shop_id INTEGER NOT NULL, id INTEGER NOT NULL, status TEXT, PRIMARY KEY (shop_id, id))",
    "CREATE TABLE cr_items (id INTEGER PRIMARY KEY AUTOINCREMENT, shop_id INTEGER, order_id INTEGER, name TEXT NOT NULL)",
    "CREATE TABLE cr_receipts (id INTEGER PRIMARY KEY AUTOINCREMENT, shop_id INTEGER NOT NULL, order_id INTEGER NOT NULL, total INTEGER NOT NULL)",
    "CREATE TABLE cr_notes (id INTEGER PRIMARY KEY AUTOINCREMENT, shop INTEGER NOT NULL, code TEXT NOT NULL)",
];
const SQLITE_TAGS: &str = "CREATE TABLE cr_tags (id INTEGER PRIMARY KEY AUTOINCREMENT, note_shop INTEGER NOT NULL, note_code TEXT NOT NULL, label TEXT NOT NULL)";
const POSTGRES_DDL: [&str; 14] = [
    "DROP TABLE IF EXISTS cr_gen",
    "CREATE TABLE cr_gen (shop_id integer NOT NULL, id bigserial PRIMARY KEY, note text)",
    "DROP TABLE IF EXISTS cr_nitems",
    "CREATE TABLE cr_nitems (id bigserial PRIMARY KEY, shop_id integer, order_id integer, name text NOT NULL)",
    "DROP TABLE IF EXISTS cr_items",
    "DROP TABLE IF EXISTS cr_receipts",
    "DROP TABLE IF EXISTS cr_orders",
    "DROP TABLE IF EXISTS cr_notes",
    "DROP TABLE IF EXISTS cr_tags",
    "CREATE TABLE cr_orders (shop_id integer NOT NULL, id integer NOT NULL, status text, PRIMARY KEY (shop_id, id))",
    "CREATE TABLE cr_items (id bigserial PRIMARY KEY, shop_id integer, order_id integer, name text NOT NULL)",
    "CREATE TABLE cr_receipts (id bigserial PRIMARY KEY, shop_id integer NOT NULL, order_id integer NOT NULL, total integer NOT NULL)",
    "CREATE TABLE cr_notes (id bigserial PRIMARY KEY, shop integer NOT NULL, code text NOT NULL)",
    "CREATE TABLE cr_tags (id bigserial PRIMARY KEY, note_shop integer NOT NULL, note_code text NOT NULL, label text NOT NULL)",
];

type Log = Arc<Mutex<Vec<String>>>;

fn record(db: &Db) -> Log {
    let log: Log = Arc::default();
    let sink = log.clone();
    db.on_statement(move |e| {
        if !e.is_transaction_control() {
            sink.lock().unwrap().push(e.sql().to_owned());
        }
    });
    log
}

fn take(log: &Log) -> Vec<String> {
    std::mem::take(&mut *log.lock().unwrap())
}

async fn guide_composite_relations(db: &Db, ddl: &[&str], dialect: Dialect) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    if dialect == Dialect::Sqlite {
        raw::execute(SQLITE_TAGS).run().on(db).await?;
    }
    let ph = |n: usize| {
        if dialect == Dialect::Sqlite {
            "?".to_owned()
        } else {
            format!("${n}")
        }
    };
    let log = record(db);

    let o1 = Purchase::new()
        .set(Purchase::shop_id, 1)
        .set(Purchase::id, 10)
        .set(Purchase::status, "open")
        .create()
        .on(db)
        .await?;
    let o2 = Purchase::new()
        .set(Purchase::shop_id, 1)
        .set(Purchase::id, 11)
        .create()
        .on(db)
        .await?;
    let o3 = Purchase::new()
        .set(Purchase::shop_id, 2)
        .set(Purchase::id, 10)
        .create()
        .on(db)
        .await?;
    let a = Item::new()
        .set(Item::shop_id, 1)
        .set(Item::order_id, 10)
        .set(Item::name, "a")
        .create()
        .on(db)
        .await?;
    let b = Item::new()
        .set(Item::shop_id, 1)
        .set(Item::order_id, 10)
        .set(Item::name, "b")
        .create()
        .on(db)
        .await?;
    // Same order id, other shop: not o1's.
    let c = Item::new()
        .set(Item::shop_id, 2)
        .set(Item::order_id, 10)
        .set(Item::name, "c")
        .create()
        .on(db)
        .await?;
    // A null component: reaches no order.
    let orphan = Item::new()
        .set(Item::shop_id, 1)
        .set(Item::name, "orphan")
        .create()
        .on(db)
        .await?;
    Receipt::new()
        .set(Receipt::shop_id, 1)
        .set(Receipt::order_id, 11)
        .set(Receipt::total, 5)
        .create()
        .on(db)
        .await?;
    take(&log);

    // has_many: one statement, the whole key.
    let loaded = Purchase::query()
        .order(Purchase::shop_id.asc())
        .order(Purchase::id.asc())
        .includes(Purchase::items)
        .all()
        .on(db)
        .await?;
    let sent = take(&log);
    assert_eq!(sent.len(), 2);
    assert_eq!(
        sent[1],
        format!(
            r#"SELECT "cr_items"."id", "cr_items"."shop_id", "cr_items"."order_id", "cr_items"."name", "cr_items"."shop_id", "cr_items"."order_id" FROM "cr_items" WHERE (("cr_items"."shop_id" = {} AND "cr_items"."order_id" = {}) OR ("cr_items"."shop_id" = {} AND "cr_items"."order_id" = {}) OR ("cr_items"."shop_id" = {} AND "cr_items"."order_id" = {}))"#,
            ph(1),
            ph(2),
            ph(3),
            ph(4),
            ph(5),
            ph(6)
        )
    );
    let names: Vec<Vec<&str>> = loaded
        .iter()
        .map(|o| {
            let mut n: Vec<&str> = o.items().iter().map(|i| i.name.as_str()).collect();
            n.sort_unstable();
            n
        })
        .collect();
    assert_eq!(names, [vec!["a", "b"], vec![], vec!["c"]]);

    // belongs_to: the owner's two columns against the target's key, in key order; an item with
    // a null component has no order and sends no key.
    let items = Item::query()
        .order(Item::id.asc())
        .includes(Item::order)
        .all()
        .on(db)
        .await?;
    take(&log);
    let orders: Vec<Option<(i32, i32)>> = items
        .iter()
        .map(|i| i.order().map(|o| (o.shop_id, o.id)))
        .collect();
    assert_eq!(orders, [Some((1, 10)), Some((1, 10)), Some((2, 10)), None]);
    assert_eq!(items[3].name, "orphan");

    // has_one over the composite key.
    let with_receipt = Purchase::query()
        .order(Purchase::shop_id.asc())
        .order(Purchase::id.asc())
        .includes(Purchase::receipt)
        .all()
        .on(db)
        .await?;
    take(&log);
    let totals: Vec<Option<i32>> = with_receipt
        .iter()
        .map(|o| o.receipt().map(|r| r.total))
        .collect();
    assert_eq!(totals, [None, Some(5), None]);

    // The record's own query: both columns, the owner's key first.
    take(&log);
    let own = o1
        .related(Purchase::items)
        .order(Item::id.asc())
        .all()
        .on(db)
        .await?;
    assert_eq!(own.iter().map(|i| i.id).collect::<Vec<_>>(), [a.id, b.id]);
    assert_eq!(
        take(&log),
        [format!(
            r#"SELECT "cr_items"."id", "cr_items"."shop_id", "cr_items"."order_id", "cr_items"."name" FROM "cr_items" WHERE "cr_items"."shop_id" = {} AND "cr_items"."order_id" = {} ORDER BY "cr_items"."id" ASC"#,
            ph(1),
            ph(2)
        )]
    );
    let parent = a.related(Item::order).first().on(db).await?;
    assert_eq!(parent.map(|o| (o.shop_id, o.id)), Some((1, 10)));
    assert!(orphan.related(Item::order).first().on(db).await?.is_none());

    // join / left_join / exists / missing.
    take(&log);
    let joined = Item::query()
        .joins(Item::order)
        .order(Item::id.asc())
        .all()
        .on(db)
        .await?;
    assert_eq!(
        joined.iter().map(|i| i.id).collect::<Vec<_>>(),
        [a.id, b.id, c.id]
    );
    assert_eq!(
        take(&log),
        [
            r#"SELECT "cr_items"."id", "cr_items"."shop_id", "cr_items"."order_id", "cr_items"."name" FROM "cr_items" INNER JOIN "cr_orders" ON "cr_orders"."shop_id" = "cr_items"."shop_id" AND "cr_orders"."id" = "cr_items"."order_id" ORDER BY "cr_items"."id" ASC"#
        ]
    );
    let owners = Purchase::query()
        .joins(Purchase::items)
        .order(Purchase::shop_id.asc())
        .order(Purchase::id.asc())
        .all()
        .on(db)
        .await?;
    assert_eq!(
        owners.iter().map(|o| (o.shop_id, o.id)).collect::<Vec<_>>(),
        [(1, 10), (1, 10), (2, 10)]
    );
    let left = Purchase::query()
        .left_joins(Purchase::items)
        .order(Purchase::shop_id.asc())
        .order(Purchase::id.asc())
        .count()
        .on(db)
        .await?;
    assert_eq!(left, 4);
    let with_items = Purchase::query()
        .filter(Purchase::items.exists())
        .distinct()
        .order(Purchase::shop_id.asc())
        .order(Purchase::id.asc())
        .all()
        .on(db)
        .await?;
    assert_eq!(
        with_items
            .iter()
            .map(|o| (o.shop_id, o.id))
            .collect::<Vec<_>>(),
        [(1, 10), (2, 10)]
    );
    let without = Purchase::query()
        .filter(Purchase::items.missing())
        .all()
        .on(db)
        .await?;
    assert_eq!(
        without
            .iter()
            .map(|o| (o.shop_id, o.id))
            .collect::<Vec<_>>(),
        [(1, 11)]
    );
    let by_name = Purchase::query()
        .filter(Purchase::items.any(Item::name.eq("c")))
        .all()
        .on(db)
        .await?;
    assert_eq!(
        by_name
            .iter()
            .map(|o| (o.shop_id, o.id))
            .collect::<Vec<_>>(),
        [(2, 10)]
    );

    // eager_load: one statement with the joined columns.
    take(&log);
    let eager = Purchase::query()
        .eager_load(Purchase::items)
        .order(Purchase::shop_id.asc())
        .order(Purchase::id.asc())
        .order(Item::id.asc())
        .all()
        .on(db)
        .await?;
    assert_eq!(take(&log).len(), 1);
    assert_eq!(
        eager.iter().map(|o| o.items().len()).collect::<Vec<_>>(),
        [2, 0, 1]
    );

    // `is`: where the link points at a record.
    let of_o1 = Item::query()
        .filter(Item::order.is(&o1)?)
        .order(Item::id.asc())
        .all()
        .on(db)
        .await?;
    assert_eq!(of_o1.iter().map(|i| i.id).collect::<Vec<_>>(), [a.id, b.id]);

    // `available`: the rows of a pool stand in for the statement when they cover the keys; the
    // pool row is matched on both columns of the link (D207 over a composite key).
    take(&log);
    let pooled = Item::query()
        .filter(Item::order.is(&o1)?)
        .order(Item::id.asc())
        .includes(Item::order.available([o1.clone(), o3.clone()]))
        .all()
        .on(db)
        .await?;
    assert_eq!(take(&log).len(), 1);
    assert_eq!(
        pooled
            .iter()
            .map(|i| i.order().map(|o| (o.shop_id, o.id)))
            .collect::<Vec<_>>(),
        [Some((1, 10)), Some((1, 10))]
    );
    // A pool that holds only the order of another shop with the same `id` covers nothing.
    let uncovered = Item::query()
        .filter(Item::order.is(&o1)?)
        .includes(Item::order.available([o3.clone()]))
        .all()
        .on(db)
        .await?;
    assert_eq!(take(&log).len(), 2);
    assert!(uncovered
        .iter()
        .all(|i| i.order().map(|o| o.shop_id) == Some(1)));

    // Writers. belongs_to assign sets both columns, clear nulls both.
    let moved = c.assoc(Item::order).set(&o2).on(db).await?;
    assert_eq!((moved.shop_id, moved.order_id), (Some(1), Some(11)));
    let again = Item::find(c.id).on(db).await?;
    assert_eq!((again.shop_id, again.order_id), (Some(1), Some(11)));
    let cleared = c.assoc(Item::order).clear().on(db).await?;
    assert_eq!((cleared.shop_id, cleared.order_id), (None, None));
    let reread = Item::find(c.id).on(db).await?;
    assert_eq!((reread.shop_id, reread.order_id), (None, None));

    // has_many create / push / delete.
    let made = o3
        .assoc(Purchase::items)
        .create(Item::new().set(Item::name, "made"))
        .on(db)
        .await?;
    assert_eq!((made.shop_id, made.order_id), (Some(2), Some(10)));
    let c = Item::find(c.id).on(db).await?;
    let pushed = o3.assoc(Purchase::items).push(&c).on(db).await?;
    let pushed = Item::find(pushed.id).on(db).await?;
    assert_eq!((pushed.shop_id, pushed.order_id), (Some(2), Some(10)));
    let freed = o3.assoc(Purchase::items).delete(&pushed).on(db).await?;
    assert_eq!(freed, 1);
    let freed_row = Item::find(c.id).on(db).await?;
    assert_eq!((freed_row.shop_id, freed_row.order_id), (None, None));

    // dependent = nullify: destroying the order frees both columns of its items.
    o1.destroy().on(db).await?;
    let a_after = Item::find(a.id).on(db).await?;
    assert_eq!((a_after.shop_id, a_after.order_id), (None, None));
    let b_after = Item::find(b.id).on(db).await?;
    assert_eq!((b_after.shop_id, b_after.order_id), (None, None));

    // primary_key = (shop, code): the owner's own columns.
    let n1 = Note::new()
        .set(Note::shop, 7)
        .set(Note::code, "x")
        .create()
        .on(db)
        .await?;
    let n2 = Note::new()
        .set(Note::shop, 7)
        .set(Note::code, "y")
        .create()
        .on(db)
        .await?;
    Tag::new()
        .set(Tag::note_shop, 7)
        .set(Tag::note_code, "x")
        .set(Tag::label, "t1")
        .create()
        .on(db)
        .await?;
    Tag::new()
        .set(Tag::note_shop, 7)
        .set(Tag::note_code, "x")
        .set(Tag::label, "t2")
        .create()
        .on(db)
        .await?;
    Tag::new()
        .set(Tag::note_shop, 8)
        .set(Tag::note_code, "x")
        .set(Tag::label, "other")
        .create()
        .on(db)
        .await?;
    let notes = Note::query()
        .order(Note::id.asc())
        .includes(Note::tags)
        .all()
        .on(db)
        .await?;
    assert_eq!(
        notes.iter().map(|n| n.tags().len()).collect::<Vec<_>>(),
        [2, 0]
    );
    let _ = (n1, n2);

    // A key component the database generates: `create` leaves it out and reads it back.
    let first = Ticket::new()
        .set(Ticket::shop_id, 1)
        .create()
        .on(db)
        .await?;
    let second = Ticket::new()
        .set(Ticket::shop_id, 1)
        .set(Ticket::note, "two")
        .create()
        .on(db)
        .await?;
    assert_eq!((first.shop_id, first.id), (1, 1));
    assert_eq!((second.shop_id, second.id), (1, 2));
    assert_eq!(
        Ticket::find((1, 2)).on(db).await?.note.as_deref(),
        Some("two")
    );

    // `insert_all` and `upsert` with the generated component: the rows get distinct ids back.
    let many = Ticket::insert_all([
        Ticket::new()
            .set(Ticket::shop_id, 3)
            .set(Ticket::note, "m1"),
        Ticket::new()
            .set(Ticket::shop_id, 3)
            .set(Ticket::note, "m2"),
    ])
    .returning()
    .on(db)
    .await?;
    assert_eq!(many.len(), 2);
    assert!(many[0].id > 2 && many[1].id > many[0].id);
    {
        use loco_orm::excluded;
        Ticket::upsert(
            Ticket::new()
                .set(Ticket::shop_id, 3)
                .set(Ticket::id, many[0].id)
                .set(Ticket::note, "changed"),
        )
        .on_conflict(Ticket::id)
        .set(Ticket::note, excluded(Ticket::note))
        .run()
        .on(db)
        .await?;
    }
    assert_eq!(
        Ticket::find((3, many[0].id)).on(db).await?.note.as_deref(),
        Some("changed")
    );
    assert_eq!(Ticket::query().count().on(db).await?, 4);

    // Nested attributes over a composite link with `inverse_of`: both columns of the link count
    // as present before `valid?`, and both are written from the owner's key.
    let nested_owner = Purchase::new()
        .set(Purchase::shop_id, 5)
        .set(Purchase::id, 50)
        .create()
        .on(db)
        .await?;
    Graph::of(&nested_owner)
        .nested(Purchase::nitems, NItemParams::new().name("n1"))
        .save()
        .on(db)
        .await?;
    let written = nested_owner.related(Purchase::nitems).all().on(db).await?;
    assert_eq!(written.len(), 1);
    assert_eq!(
        (written[0].shop_id, written[0].order_id),
        (Some(5), Some(50))
    );

    // More owners than one statement takes: SQLite refuses an expression nested deeper than
    // 1000, so the preload reads the keys in chunks (D206).
    for n in 0..1200 {
        let owner = Purchase::new()
            .set(Purchase::shop_id, 9)
            .set(Purchase::id, n)
            .create()
            .on(db)
            .await?;
        Item::new()
            .set(Item::shop_id, 9)
            .set(Item::order_id, n)
            .set(Item::name, "bulk")
            .create()
            .on(db)
            .await?;
        if n % 400 == 0 {
            Item::new()
                .set(Item::shop_id, 9)
                .set(Item::order_id, n)
                .set(Item::name, "bulk 2")
                .create()
                .on(db)
                .await?;
        }
        let _ = owner;
    }
    let owners = Purchase::query()
        .filter(Purchase::shop_id.eq(9))
        .order(Purchase::id.asc())
        .includes(Purchase::items)
        .all()
        .on(db)
        .await?;
    assert_eq!(owners.len(), 1200);
    assert_eq!(owners.iter().map(|o| o.items().len()).sum::<usize>(), 1203);
    assert_eq!(owners[800].items().len(), 2);
    Ok(())
}

/// The checks are one long async fn, whose unoptimized future is larger than a test thread's default
/// stack in a debug build (D771, D2104): run it on a thread with room for it.
fn on_big_stack<F, Fut>(make: F) -> Result<()>
where
    F: FnOnce() -> Fut + Send + 'static,
    Fut: std::future::Future<Output = Result<()>>,
{
    std::thread::Builder::new()
        .stack_size(256 * 1024 * 1024)
        .spawn(move || {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("runtime")
                .block_on(make())
        })
        .expect("thread")
        .join()
        .expect("the checks panicked")
}

#[test]
fn sqlite() -> Result<()> {
    on_big_stack(sqlite_run)
}

async fn sqlite_run() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    // Boxed: the unoptimized future is too big for a test thread's stack (D1831).
    Box::pin(guide_composite_relations(&db, &SQLITE_DDL, Dialect::Sqlite)).await
}

#[test]
fn postgres() -> Result<()> {
    on_big_stack(postgres_run)
}

async fn postgres_run() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("cr_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    Box::pin(guide_composite_relations(
        &db,
        &POSTGRES_DDL,
        Dialect::Postgres,
    ))
    .await?;
    for table in [
        "cr_gen",
        "cr_nitems",
        "cr_items",
        "cr_receipts",
        "cr_orders",
        "cr_notes",
        "cr_tags",
    ] {
        raw::execute(&format!("DROP TABLE {table}"))
            .run()
            .on(&db)
            .await?;
    }
    Ok(())
}
