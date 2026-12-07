//! Unit VA (D221): model-level validation (`#[model(validate = f)]`), the single-row `update`
//! path, association validation, a generated `Uuid` key. SQLite always, Postgres when
//! `ORM_PG_URL` is set. `docs/guide/querying.md` §121 is `guide_model_validate`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use loco_orm::error::ErrorKind;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::validate::Validator;

/// A booking: the end must come after the start (a rule over two columns), a closed shop takes
/// none (`base`), and a new booking may not start in the past (`on = create`).
#[model(
    table = "va_bookings",
    validate = ends_after_start,
    validate(with = not_in_the_past, on = create)
)]
pub struct Booking {
    pub id: Id<Booking>,
    pub shop: String,
    pub starts: i64,
    pub ends: i64,
    #[validate(length(min = 2))]
    pub note: Option<String>,
}

fn ends_after_start(v: &Validator<Booking>) {
    let (Some(starts), Some(ends)) = (v.get(Booking::starts), v.get(Booking::ends)) else {
        return;
    };
    if ends <= starts {
        v.error(Booking::ends, "must be after the start");
    }
    if v.get(Booking::shop).as_deref() == Some("closed") {
        v.base("the shop is closed");
    }
}

fn not_in_the_past(v: &Validator<Booking>) {
    if v.get(Booking::starts).is_some_and(|s| s < 0) {
        v.error_kind(Booking::starts, ErrorKind::Invalid);
    }
}

/// A `Uuid` primary key the application generates (`#[column(generate = f)]` on a key).
#[model(table = "va_notes")]
pub struct Note {
    #[key]
    #[column(generate = Uuid::new_v4)]
    pub id: Uuid,
    pub body: String,
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE va_notes (id TEXT PRIMARY KEY, body TEXT NOT NULL)",
    "CREATE TABLE va_bookings (id INTEGER PRIMARY KEY AUTOINCREMENT, shop TEXT NOT NULL, \
     starts INTEGER NOT NULL, ends INTEGER NOT NULL, note TEXT)",
];

const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS va_notes",
    "CREATE TABLE va_notes (id uuid PRIMARY KEY, body text NOT NULL)",
    "DROP TABLE IF EXISTS va_bookings",
    "CREATE TABLE va_bookings (id bigserial PRIMARY KEY, shop text NOT NULL, \
     starts bigint NOT NULL, ends bigint NOT NULL, note text)",
];

fn on(error: &Error, column: impl loco_orm::error::ErrorKey) -> Vec<String> {
    match error {
        Error::Validation(e) => e.on(column).map(str::to_owned).collect(),
        other => panic!("not a validation error: {other}"),
    }
}

fn full(error: &Error) -> Vec<String> {
    match error {
        Error::Validation(e) => e.full_messages(),
        other => panic!("not a validation error: {other}"),
    }
}

macro_rules! booking {
    ($starts:expr, $ends:expr) => {
        Booking::new().shop("open").starts($starts).ends($ends)
    };
}

/// Rails `validate :ends_after_start`, `errors.add(:base, ..)`, `valid?`.
async fn guide_model_validate(db: &Db) -> Result<()> {
    let bad = booking!(5, 5).create(db).await.unwrap_err();
    assert_eq!(on(&bad, Booking::ends), vec!["must be after the start"]);
    assert_eq!(full(&bad), vec!["Ends must be after the start"]);
    let closed = Booking::new()
        .shop("closed")
        .starts(1)
        .ends(2)
        .create(db)
        .await
        .unwrap_err();
    assert_eq!(full(&closed), vec!["the shop is closed"]);
    assert!(booking!(1, 2).validate().is_ok());
    Ok(())
}

/// A generated `Uuid` key is filled before the INSERT by `create`, `insert_many` and `upsert`;
/// a key the caller gives is kept.
async fn generated_uuid_key(db: &Db) -> Result<()> {
    let a = Note::new().body("a").create(db).await?;
    assert_ne!(a.id, Uuid::nil());
    assert_eq!(Note::find(a.id, db).await?.body, "a");
    let given = Uuid::from_u128(7);
    let b = Note::new().id(given).body("b").create(db).await?;
    assert_eq!(b.id, given);
    let many = Note::insert_many([Note::new().body("c"), Note::new().body("d")])
        .returning(db)
        .await?;
    assert_ne!(many[0].id, many[1].id);
    assert_ne!(many[0].id, Uuid::nil());
    Note::upsert(Note::new().body("e"))
        .on_conflict(Note::id)
        .ignore()
        .run(db)
        .await?;
    assert_eq!(Note::query().count(db).await?, 5);
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run(db).await?;
    }
    generated_uuid_key(db).await?;
    guide_model_validate(db).await?;
    // Field rules and the model-level validator both report, field rules first.
    let both = booking!(3, 1).note("x").create(db).await.unwrap_err();
    assert_eq!(
        full(&both),
        vec![
            "Note is too short (minimum is 2 characters)",
            "Ends must be after the start"
        ]
    );
    // `on = create`: the past is refused on a create only.
    let past = booking!(-4, 1).create(db).await.unwrap_err();
    assert_eq!(on(&past, Booking::starts), vec!["is invalid"]);
    let ok = booking!(1, 9).create(db).await?;
    let moved = ok.clone().change().starts(-4).update(db).await?;
    assert_eq!(moved.starts, -4);
    // Update: the validator sees the stored row with the changeset applied, so changing
    // only `ends` is checked against the stored `starts`; unrelated updates run it too.
    let err = moved
        .clone()
        .change()
        .ends(-10)
        .update(db)
        .await
        .unwrap_err();
    assert_eq!(on(&err, Booking::ends), vec!["must be after the start"]);
    assert_eq!(Booking::find(moved.id, db).await?.ends, 9);
    assert!(moved.clone().change().note("ok").validate().is_ok());
    assert!(moved.clone().change().ends(-9).validate().is_err());
    assert!(moved
        .clone()
        .change()
        .ends(-9)
        .validate_with(db)
        .await
        .is_err());
    // `skip_validation` skips the model-level validator too.
    let skipped = moved.change().ends(-10).skip_validation().update(db).await?;
    assert_eq!(skipped.ends, -10);
    // `insert_many` checks every row before the first statement.
    let rows = [booking!(1, 2), booking!(4, 4)];
    let result = db
        .transaction(async |tx| Booking::insert_many(rows).run(tx).await)
        .await;
    assert!(matches!(result, Err(Error::Validation(_))));
    assert_eq!(Booking::query().count(db).await?, 1);
    // `upsert` and `upsert_many`.
    let up = Booking::upsert(booking!(7, 7))
        .on_conflict(Booking::id)
        .ignore()
        .run(db)
        .await;
    assert!(matches!(up, Err(Error::Validation(_))));
    let up = Booking::upsert_many([booking!(7, 8), booking!(9, 9)])
        .on_conflict(Booking::id)
        .ignore()
        .run(db)
        .await;
    assert!(matches!(up, Err(Error::Validation(_))));
    assert_eq!(Booking::query().count(db).await?, 1);
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        eprintln!("va_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for statement in ["DROP TABLE va_bookings", "DROP TABLE va_notes"] {
        raw::execute(statement).run(&db).await?;
    }
    Ok(())
}
