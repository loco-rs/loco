//! PostgreSQL array and bytea rows whose oracle trace had no native Rust test (ST's
//! deferred audit): `PostgresqlArrayTest` and `PostgresqlByteaTest`. PostgreSQL only when
//! `ORM_PG_URL` is set (arrays do not exist on SQLite); the bytea rows also run on SQLite.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use loco_orm::fixtures::Fixtures;
use loco_orm::migrate::{Change, Direction, Migrations, Migrator, Schema};
use loco_orm::pg::{Box2D, Point};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{Dialect, NaiveDateTime};

#[model(table_name = "cw_pab_arrays")]
pub struct PgArray {
    pub id: Id<PgArray>,
    #[validate(uniqueness)]
    pub tags: Vec<String>,
    pub timestamps: Vec<NaiveDateTime>,
}

#[model(table_name = "cw_pab_boxes")]
pub struct Boxes {
    pub id: Id<Boxes>,
    pub shapes: Vec<Box2D>,
}

#[model(table_name = "cw_pab_bytes")]
pub struct Bin {
    pub id: Id<Bin>,
    pub payload: Option<Vec<u8>>,
}

/// The tests share PostgreSQL tables, so they take turns.
static TURN: scratch::Serial = scratch::Serial::new("cw_pg_array_bytea_TURN");

async fn pg() -> Option<Db> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("cw_pg_array_bytea: ORM_PG_URL is not set; the Postgres run is skipped");
        return None;
    };
    Some(Db::connect(&url).await.unwrap())
}

async fn arrays(db: &Db) {
    raw::execute("DROP TABLE IF EXISTS cw_pab_arrays CASCADE")
        .run()
        .on(db)
        .await
        .unwrap();
    raw::execute(
        "CREATE TABLE cw_pab_arrays (id bigserial PRIMARY KEY, tags text[] NOT NULL, \
         timestamps timestamp[] NOT NULL DEFAULT '{}')",
    )
    .run()
    .on(db)
    .await
    .unwrap();
}

async fn bytes_table(db: &Db, dialect: Dialect) {
    let cascade = if dialect == Dialect::Sqlite {
        ""
    } else {
        " CASCADE"
    };
    raw::execute(&format!("DROP TABLE IF EXISTS cw_pab_bytes{cascade}"))
        .run()
        .on(db)
        .await
        .unwrap();
    let (pk, ty) = match dialect {
        Dialect::Sqlite => ("INTEGER PRIMARY KEY", "BLOB"),
        _ => ("bigserial PRIMARY KEY", "bytea"),
    };
    raw::execute(&format!(
        "CREATE TABLE cw_pab_bytes (id {pk}, payload {ty})"
    ))
    .run()
    .on(db)
    .await
    .unwrap();
}

/// `PostgresqlArrayTest#test_quoting_non_standard_delimiters`: elements holding the
/// delimiter (`,` for most types, `;` for `box`) are quoted so they survive. Rails asserts
/// the serialized literal of an `OID::Array` built with a `;` delimiter; loco-orm has no
/// public literal serializer, so this asserts the observable contract: `text[]` elements
/// containing `,` and `;` round-trip, and `box[]` (the one built-in `;`-delimited array
/// type) round-trips, in both orders.
#[tokio::test]
async fn quoting_non_standard_delimiters() {
    let _turn = TURN.lock().await;
    let Some(db) = pg().await else { return };
    arrays(&db).await;
    for strings in [
        vec!["hello,".to_owned(), "world;".to_owned()],
        vec![
            "a;b".to_owned(),
            "c,d".to_owned(),
            "{e}".to_owned(),
            "q\"u\\o".to_owned(),
        ],
    ] {
        let row = PgArray::new()
            .set(PgArray::tags, strings.clone())
            .set(PgArray::timestamps, vec![])
            .create()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(PgArray::find(row.id).on(&db).await.unwrap().tags, strings);
        // The element count is what the server parsed, not a lucky re-join.
        let n = PgArray::query()
            .filter(PgArray::id.eq(row.id))
            .filter(PgArray::tags.contains([strings[0].as_str()]))
            .count()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(n, 1);
    }
    raw::execute("DROP TABLE IF EXISTS cw_pab_boxes CASCADE")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("CREATE TABLE cw_pab_boxes (id bigserial PRIMARY KEY, shapes box[] NOT NULL)")
        .run()
        .on(&db)
        .await
        .unwrap();
    let boxes = vec![
        Box2D {
            upper_right: Point::new(2.0, 3.0),
            lower_left: Point::new(0.0, 1.0),
        },
        Box2D {
            upper_right: Point::new(9.5, 8.5),
            lower_left: Point::new(-1.0, -2.0),
        },
    ];
    let row = Boxes::new()
        .set(Boxes::shapes, boxes.clone())
        .create()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(Boxes::find(row.id).on(&db).await.unwrap().shapes, boxes);
}

/// `PostgresqlArrayTest#test_uniqueness_validation`: `validates_uniqueness_of :tags` on an
/// array column. The first record saves; an equal array on a second is refused with
/// "has already been taken" on `tags`.
#[tokio::test]
async fn uniqueness_validation() {
    let _turn = TURN.lock().await;
    let Some(db) = pg().await else { return };
    arrays(&db).await;
    let tags = vec!["black".to_owned(), "blue".to_owned()];
    PgArray::new()
        .set(PgArray::tags, tags.clone())
        .set(PgArray::timestamps, vec![])
        .create()
        .on(&db)
        .await
        .expect("e1 is persisted");
    let e2 = PgArray::new()
        .set(PgArray::tags, tags)
        .set(PgArray::timestamps, vec![])
        .create()
        .on(&db)
        .await
        .expect_err("e2 shouldn't be valid");
    match e2 {
        Error::Validation(e) => {
            let msgs: Vec<&str> = e.on(PgArray::tags).collect();
            assert_eq!(msgs, ["has already been taken"]);
        }
        other => panic!("expected a validation error, got {other:?}"),
    }
    assert_eq!(PgArray::query().count().on(&db).await.unwrap(), 1);
    // A different array is fine (element order matters, as `=` on arrays does).
    PgArray::new()
        .set(PgArray::tags, vec!["blue".to_owned(), "black".to_owned()])
        .set(PgArray::timestamps, vec![])
        .create()
        .on(&db)
        .await
        .expect("reordered array is distinct");
}

/// `PostgresqlArrayTest#test_precision_is_respected_on_timestamp_columns`: a `timestamp[]`
/// keeps its sub-second part (Rails: `usec == 123`) on create and again after reload.
#[tokio::test]
async fn precision_is_respected_on_timestamp_columns() {
    let _turn = TURN.lock().await;
    let Some(db) = pg().await else { return };
    arrays(&db).await;
    let time = chrono::NaiveDate::from_ymd_opt(2024, 5, 6)
        .unwrap()
        .and_hms_micro_opt(7, 8, 9, 123)
        .unwrap();
    let record = PgArray::new()
        .set(PgArray::tags, Vec::<String>::new())
        .set(PgArray::timestamps, vec![time])
        .create()
        .on(&db)
        .await
        .unwrap();
    use chrono::Timelike;
    assert_eq!(record.timestamps[0].nanosecond() / 1000, 123);
    let reloaded = PgArray::find(record.id).on(&db).await.unwrap();
    assert_eq!(reloaded.timestamps, vec![time]);
    assert_eq!(reloaded.timestamps[0].nanosecond() / 1000, 123);
}

/// `PostgresqlArrayTest#test_insert_fixture`: a fixture row with an array value, one
/// element holding single quotes (`val3_with_'_multiple_quote_'_chars`), is inserted and
/// read back unchanged. The loco-orm form of `insert_fixture` is `Fixtures`.
#[tokio::test]
async fn insert_fixture() {
    let _turn = TURN.lock().await;
    let Some(db) = pg().await else { return };
    arrays(&db).await;
    let fx = Fixtures::new()
        .table::<PgArray>("one:\n  tags: [val1, val2, \"val3_with_'_multiple_quote_'_chars\"]\n")
        .unwrap();
    let tx = db.begin().await.unwrap();
    assert_eq!(fx.load().on(&tx).await.unwrap(), 1);
    let last = PgArray::query()
        .order(PgArray::id.desc())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .expect("a row");
    assert_eq!(
        last.tags,
        ["val1", "val2", "val3_with_'_multiple_quote_'_chars"]
    );
}

struct BinaryTable;
impl Change for BinaryTable {
    fn change(&self, s: &mut Schema) {
        s.create_table("cw_pab_limitless", |t| {
            t.binary("payload").null();
        });
    }
}

/// `PostgresqlByteaTest#test_binary_columns_are_limitless_the_upper_limit_is_one_GB`:
/// Rails asserts `type_to_sql(:binary, limit: 100_000) == "bytea"` and that a limit of
/// 4294967295 raises. Here a `binary` column is always plain `bytea` (the DDL carries no
/// length) and `limit()` on one is rejected as a build error rather than translated. The
/// 1 GB ceiling is the server's, and a 1 GB bind would need >1 GB of RAM twice over in CI,
/// so the data half stores and reads back 4 MiB (well past the 8 KB page and TOAST
/// threshold, so the value really goes out of line) byte for byte.
#[tokio::test]
async fn limitless_1gb() {
    let _turn = TURN.lock().await;
    // DDL: no limit on bytea, in either dialect.
    let db = Db::connect("sqlite::memory:").await.unwrap();
    let up = Migrator::new(&db, Migrations::new().add(1, "bin", BinaryTable));
    let pg_sql = up
        .plan(Direction::Up, Dialect::Postgres)
        .unwrap()
        .join("\n");
    assert!(pg_sql.contains("\"payload\" bytea"), "{pg_sql}");
    assert!(!pg_sql.to_lowercase().contains("bytea("), "{pg_sql}");

    // A limit on a binary column is either refused or rendered as plain `bytea` (IN D788); it is
    // never a `bytea(n)` cap.
    struct Limited;
    impl Change for Limited {
        fn change(&self, s: &mut Schema) {
            s.create_table("cw_pab_limited", |t| {
                t.binary("payload").limit(100_000);
            });
        }
    }
    let bad = Migrator::new(&db, Migrations::new().add(1, "bin", Limited))
        .plan(Direction::Up, Dialect::Postgres);
    if let Ok(sql) = bad {
        let sql = sql.join("\n").to_lowercase();
        assert!(sql.contains("bytea") && !sql.contains("bytea("), "{sql}");
    }

    // Data: a multi-megabyte value survives, on SQLite and (when set) PostgreSQL.
    let big: Vec<u8> = (0..4 * 1024 * 1024_u32).map(|i| (i % 251) as u8).collect();
    bytes_table(&db, Dialect::Sqlite).await;
    let row = Bin::new()
        .set(Bin::payload, Some(big.clone()))
        .create()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(
        Bin::find(row.id).on(&db).await.unwrap().payload,
        Some(big.clone())
    );
    if let Some(pgdb) = pg().await {
        bytes_table(&pgdb, Dialect::Postgres).await;
        let row = Bin::new()
            .set(Bin::payload, Some(big.clone()))
            .create()
            .on(&pgdb)
            .await
            .unwrap();
        assert_eq!(
            Bin::find(row.id).on(&pgdb).await.unwrap().payload,
            Some(big)
        );
    }
}

/// `PostgresqlByteaTest#test_type_cast_binary_converts_the_encoding`: Rails checks that a
/// UTF-8 string deserialized by the binary type comes back as `ASCII-8BIT`, i.e. raw
/// bytes with no character-set interpretation. Rust has no per-string encoding; the
/// equivalent is that bytes are never transcoded: the UTF-8 bytes of `"\u{1F}\u{8B}"`
/// and a lone `0x8B`/`0xFF` (invalid UTF-8) both come back identical, and the server
/// stores exactly those bytes (`length(payload)` counts bytes, not characters).
#[tokio::test]
async fn type_cast_binary_converts_the_encoding() {
    let _turn = TURN.lock().await;
    let utf8 = "\u{1F}\u{8B}".as_bytes().to_vec();
    assert_eq!(utf8, [0x1F, 0xC2, 0x8B]);
    let invalid = vec![0x1F, 0x8B, 0xFF, 0x00, 0xC3];
    let db = Db::connect("sqlite::memory:").await.unwrap();
    bytes_table(&db, Dialect::Sqlite).await;
    let pgdb = pg().await;
    if let Some(p) = &pgdb {
        bytes_table(p, Dialect::Postgres).await;
    }
    for (db, length) in [
        (Some(&db), "length(payload)"),
        (pgdb.as_ref(), "octet_length(payload)"),
    ] {
        let Some(db) = db else { continue };
        for data in [&utf8, &invalid] {
            let row = Bin::new()
                .set(Bin::payload, Some(data.clone()))
                .create()
                .on(db)
                .await
                .unwrap();
            assert_eq!(
                &Bin::find(row.id).on(db).await.unwrap().payload.unwrap(),
                data
            );
            let (stored,): (i64,) = raw::query(&format!(
                "SELECT {length} FROM cw_pab_bytes WHERE id = {}",
                row.id
            ))
            .one()
            .on(db)
            .await
            .unwrap();
            assert_eq!(usize::try_from(stored).unwrap(), data.len());
        }
    }
}

/// `PostgresqlByteaTest#test_type_case_nil` (with `test_read_nil_value` /
/// `test_write_nil`): an explicit nil stays nil through the type, on write and on read, and
/// is distinct from an empty value.
#[tokio::test]
async fn explicit_nil() {
    let _turn = TURN.lock().await;
    let db = Db::connect("sqlite::memory:").await.unwrap();
    bytes_table(&db, Dialect::Sqlite).await;
    let pgdb = pg().await;
    if let Some(p) = &pgdb {
        bytes_table(p, Dialect::Postgres).await;
    }
    for db in [Some(&db), pgdb.as_ref()].into_iter().flatten() {
        let nil = Bin::new()
            .set(Bin::payload, None)
            .create()
            .on(db)
            .await
            .unwrap();
        assert_eq!(nil.payload, None);
        assert_eq!(Bin::find(nil.id).on(db).await.unwrap().payload, None);
        let empty = Bin::new()
            .set(Bin::payload, Some(Vec::new()))
            .create()
            .on(db)
            .await
            .unwrap();
        assert_eq!(
            Bin::find(empty.id).on(db).await.unwrap().payload,
            Some(Vec::new())
        );
        let nulls = Bin::query()
            .filter(Bin::payload.is_null())
            .count()
            .on(db)
            .await
            .unwrap();
        assert_eq!(nulls, 1);
    }
}
