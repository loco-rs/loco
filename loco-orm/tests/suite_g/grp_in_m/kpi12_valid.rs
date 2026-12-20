//! KPI 12 (D1700): the validation features (custom, format, length, numericality, presence,
//! uniqueness) and the write features (increment, timestamps, touch) executed under the
//! contexts of the maturity space on SQLite and PostgreSQL (when `ORM_PG_URL` is set).

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use loco_orm::error::ErrorKind;
use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions};

#[allow(
    clippy::trivially_copy_pass_by_ref,
    reason = "the validator signature the macro calls is `fn(&T)`"
)]
fn even(n: &i32) -> std::result::Result<(), String> {
    if n % 2 == 0 {
        Ok(())
    } else {
        Err("must be even".to_owned())
    }
}

fn is_code(code: &str) -> bool {
    code.len() == 3 && code.bytes().all(|b| b.is_ascii_uppercase())
}

#[model(table_name = "kv_items")]
pub struct Item {
    pub id: Id<Item>,
    #[validate(presence, length(minimum = 3, maximum = 8))]
    pub name: String,
    #[validate(uniqueness)]
    pub slug: String,
    #[validate(format = is_code)]
    pub code: Option<String>,
    #[validate(numericality, custom = even)]
    pub qty: Option<i32>,
    pub hits: Option<i32>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

const SQLITE_DDL: [&str; 1] = [
    "CREATE TABLE kv_items (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, \
     slug TEXT NOT NULL, code TEXT, qty INTEGER, hits INTEGER, \
     created_at TIMESTAMP NOT NULL, updated_at TIMESTAMP NOT NULL)",
];
const PG_DDL: [&str; 1] = [
    "CREATE TABLE kv_items (id bigserial PRIMARY KEY, name text NOT NULL, slug text NOT NULL, \
     code text, qty integer, hits integer, \
     created_at timestamptz NOT NULL, updated_at timestamptz NOT NULL)",
];

static SEQ: AtomicU32 = AtomicU32::new(0);

fn slug() -> String {
    format!("s{}", SEQ.fetch_add(1, Ordering::SeqCst))
}

fn kinds(error: &Error, column: impl loco_orm::error::ErrorKey) -> Vec<ErrorKind> {
    match error {
        Error::Validation(errors) => errors.kinds_on(column).cloned().collect(),
        other => panic!("expected a validation error, got {other}"),
    }
}

async fn create_tables(db: &Db, ddl: &[&str]) {
    for s in ddl {
        raw::execute(s).run().on(db).await.unwrap();
    }
}

macro_rules! valid {
    ($slug:expr) => {
        valid!($slug, "widget")
    };
    ($slug:expr, $name:expr) => {
        Item::new()
            .set(Item::name, $name)
            .set(Item::slug, $slug)
            .set(Item::qty, 2)
    };
}

/// Every feature once, on one executor.
async fn battery(ex: &impl loco_orm::Primary) -> Result<()> {
    // valid.presence + valid.length: blank, too short, too long.
    let blank = valid!(slug(), "").create().on(ex).await.unwrap_err();
    assert_eq!(kinds(&blank, Item::name)[0], ErrorKind::Blank);
    let short = valid!(slug(), "ab").create().on(ex).await.unwrap_err();
    assert_eq!(
        kinds(&short, Item::name),
        [ErrorKind::TooShort { count: 3 }]
    );
    let long = valid!(slug(), "abcdefghi")
        .create()
        .on(ex)
        .await
        .unwrap_err();
    assert_eq!(kinds(&long, Item::name), [ErrorKind::TooLong { count: 8 }]);

    // valid.format: the predicate decides.
    let bad = valid!(slug())
        .set(Item::code, "abc".to_owned())
        .create()
        .on(ex)
        .await
        .unwrap_err();
    assert_eq!(kinds(&bad, Item::code), [ErrorKind::Invalid]);
    let coded = valid!(slug())
        .set(Item::code, "ABC".to_owned())
        .create()
        .on(ex)
        .await?;
    assert_eq!(coded.code.as_deref(), Some("ABC"));

    // valid.numericality: a missing number is not a number.
    let nan = Item::new()
        .set(Item::name, "widget")
        .set(Item::slug, slug())
        .create()
        .on(ex)
        .await
        .unwrap_err();
    assert_eq!(
        kinds(&nan, Item::qty),
        [ErrorKind::NotANumber { value: None }]
    );

    // valid.custom: the function's message lands on the column.
    let odd = valid!(slug())
        .set(Item::qty, 3)
        .create()
        .on(ex)
        .await
        .unwrap_err();
    assert_eq!(kinds(&odd, Item::qty), [ErrorKind::Custom]);
    let Error::Validation(errors) = &odd else {
        panic!("not a validation error");
    };
    assert_eq!(errors.on(Item::qty).collect::<Vec<_>>(), ["must be even"]);

    // valid.uniqueness: the second row with a slug is Taken, in the write and in validate_with.
    let s = slug();
    let first = valid!(s.clone()).create().on(ex).await?;
    let dup = valid!(s.clone()).create().on(ex).await.unwrap_err();
    assert_eq!(kinds(&dup, Item::slug), [ErrorKind::Taken]);
    let dup = valid!(s.clone()).validate_with().on(ex).await.unwrap_err();
    assert_eq!(kinds(&dup, Item::slug), [ErrorKind::Taken]);
    assert_eq!(
        Item::query()
            .filter(Item::slug.eq(s.as_str()))
            .count()
            .on(ex)
            .await?,
        1
    );

    // write.timestamps: both set on create, only updated_at moves on update.
    assert_eq!(first.created_at, first.updated_at);
    tokio::time::sleep(Duration::from_millis(30)).await;
    let renamed = first
        .clone()
        .change()
        .set(Item::name, "gadget")
        .update()
        .on(ex)
        .await?;
    assert_eq!(renamed.created_at, first.created_at);
    assert!(renamed.updated_at > first.updated_at);

    // write.touch: updated_at moves, nothing else.
    tokio::time::sleep(Duration::from_millis(30)).await;
    let touched = renamed.touch().on(ex).await?;
    assert!(touched.updated_at > renamed.updated_at);
    assert_eq!(touched.created_at, renamed.created_at);
    assert_eq!(touched.name, "gadget");

    // write.increment: COALESCE(col, 0) + n on a NULL counter, then a decrement; updated_at
    // stays put unless `touch` says so.
    assert_eq!(first.hits, None);
    Item::counters([first.id])
        .add(Item::hits, 2)
        .update()
        .on(ex)
        .await?;
    Item::counters([first.id])
        .add(Item::hits, 3)
        .update()
        .on(ex)
        .await?;
    let counted = Item::find(first.id).on(ex).await?;
    assert_eq!(counted.hits, Some(5));
    assert_eq!(counted.updated_at, touched.updated_at);
    tokio::time::sleep(Duration::from_millis(30)).await;
    Item::counters([first.id])
        .add(Item::hits, -1)
        .touch()
        .update()
        .on(ex)
        .await?;
    let counted = Item::find(first.id).on(ex).await?;
    assert_eq!(counted.hits, Some(4));
    assert!(counted.updated_at > touched.updated_at);
    Ok(())
}

async fn each_db(
    name: &str,
    opts: impl Fn(ConnectOptions) -> ConnectOptions,
) -> scratch::Held<Vec<(&'static str, Db)>> {
    let mut out = Vec::new();
    let dir = scratch::path(format!("kpi12v_{name}_{}.db", std::process::id()));
    let _ = std::fs::remove_file(&dir);
    let url = format!("sqlite://{}?mode=rwc", dir.display());
    let db = Db::connect_with(opts(ConnectOptions::new(&url)))
        .await
        .unwrap();
    create_tables(&db, &SQLITE_DDL).await;
    out.push(("sqlite", db));
    if let Ok(pg_url) = crate::common::pg_server_url() {
        let admin = Db::connect(&pg_url).await.unwrap();
        let schema = format!("kv_{name}");
        for sql in [
            format!("DROP SCHEMA IF EXISTS {schema} CASCADE"),
            format!("CREATE SCHEMA {schema}"),
        ] {
            raw::execute(&sql).run().on(&admin).await.unwrap();
        }
        let o = opts(
            ConnectOptions::new(&pg_url)
                .session_variable("search_path", loco_orm::SessionValue::Text(schema)),
        );
        let db = Db::connect_with(o).await.unwrap();
        create_tables(&db, &PG_DDL).await;
        out.push(("postgres", db));
    }
    scratch::Held::new(out, [dir])
}

macro_rules! nest {
    ($ex:expr;) => { battery($ex).await };
    ($ex:expr; $x:ident $($rest:ident)*) => {
        $ex.transaction(async |$x| -> Result<()> { nest!($x; $($rest)*) }).await
    };
}

#[tokio::test]
async fn v_pool() {
    for (_, db) in each_db("pool", |o| o).await {
        battery(&db).await.unwrap();
    }
}
#[tokio::test]
async fn v_tx() {
    for (_, db) in each_db("tx", |o| o).await {
        nest!(&db; t).unwrap();
    }
}
#[tokio::test]
async fn v_savepoint_d1() {
    for (_, db) in each_db("sp1", |o| o).await {
        nest!(&db; t s1).unwrap();
    }
}
#[tokio::test]
async fn v_pool_size_1() {
    for (_, db) in each_db("p1", |o| o.max_connections(1)).await {
        battery(&db).await.unwrap();
        nest!(&db; t s1).unwrap();
    }
}
