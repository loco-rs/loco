//! Feature `validations` (KPI 7) and the guide page `basics.md` §18: every rule kind, a
//! rule limited to a context, a cross-column rule in the callback chain, `skip_validation`,
//! `validate()` and `validate_with(db)`. `guide_page` below is the page's example.
//! SQLite always, PostgreSQL when `ORM_PG_URL` is set.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use loco_orm::error::{ErrorKind, ValidationErrors};
use loco_orm::prelude::*;
use loco_orm::raw;

#[allow(
    clippy::trivially_copy_pass_by_ref,
    reason = "the validator signature the macro calls is `fn(&T)`"
)]
fn accepted(terms: &bool) -> std::result::Result<(), String> {
    if *terms {
        Ok(())
    } else {
        Err("must be accepted".to_owned())
    }
}

fn is_code(code: &str) -> bool {
    code.len() == 3 && code.bytes().all(|b| b.is_ascii_uppercase())
}

#[model(table_name = "fva_events", callbacks)]
pub struct Event {
    pub id: Id<Event>,
    #[validate(presence, length(minimum = 3, maximum = 40))]
    pub title: String,
    #[validate(uniqueness(case_insensitive, message = "is already booked"))]
    pub slug: String,
    #[validate(range(min = 1, max = 500))]
    pub seats: i32,
    #[validate(inclusion = ["talk".to_string(), "workshop".to_string()])]
    pub kind: String,
    #[validate(format = is_code)]
    pub room: Option<String>,
    #[validate(email)]
    pub contact: String,
    #[validate(custom = accepted)]
    pub terms: bool,
    #[validate(presence, on = update)]
    pub note: Option<String>,
    pub starts_at: Timestamp,
    pub ends_at: Timestamp,
}

impl Callbacks for Event {
    fn callbacks(chain: &mut Chain<Self>) {
        // A rule over two columns: add to the same errors the declared rules fill.
        chain.validate(|draft, errors| {
            if let (Some(starts), Some(ends)) =
                (draft.get(Self::starts_at), draft.get(Self::ends_at))
                && ends <= starts
            {
                errors.add(Self::ends_at, "must be after starts_at");
            }
        });
    }
}

const SQLITE_DDL: [&str; 1] = [
    "CREATE TABLE fva_events (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL, \
     slug TEXT NOT NULL, seats INTEGER NOT NULL, kind TEXT NOT NULL, room TEXT, \
     contact TEXT NOT NULL, terms BOOLEAN NOT NULL, note TEXT, \
     starts_at TIMESTAMP NOT NULL, ends_at TIMESTAMP NOT NULL)",
];
const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS fva_events",
    "CREATE TABLE fva_events (id bigserial PRIMARY KEY, title text NOT NULL, \
     slug text NOT NULL, seats integer NOT NULL, kind text NOT NULL, room text, \
     contact text NOT NULL, terms boolean NOT NULL, note text, \
     starts_at timestamptz NOT NULL, ends_at timestamptz NOT NULL)",
];

fn kinds(error: &Error, column: impl loco_orm::error::ErrorKey) -> Vec<ErrorKind> {
    match error {
        Error::Validation(errors) => errors.kinds_on(column).cloned().collect(),
        other => panic!("expected a validation error, got {other}"),
    }
}

fn kinds_in(errors: &ValidationErrors, column: impl loco_orm::error::ErrorKey) -> Vec<ErrorKind> {
    errors.kinds_on(column).cloned().collect()
}

/// What a test varies; `Spec::ok()` satisfies every rule.
struct Spec {
    title: &'static str,
    slug: &'static str,
    seats: i32,
    kind: &'static str,
    room: Option<&'static str>,
    contact: &'static str,
    terms: bool,
    hours: i64,
}

impl Spec {
    const fn ok() -> Self {
        Self {
            title: "Rust night",
            slug: "rust-night",
            seats: 40,
            kind: "talk",
            room: None,
            contact: "host@example.test",
            terms: true,
            hours: 2,
        }
    }
}

/// `good!(db)` or `good!(db, Spec { title: "ab", ..Spec::ok() })`: the create shape.
macro_rules! good {
    ($db:expr) => {
        good!($db, Spec::ok())
    };
    ($db:expr, $spec:expr) => {{
        let spec = $spec;
        let now = $db.now();
        Event::new()
            .set(Event::title, spec.title)
            .set(Event::slug, spec.slug)
            .set(Event::seats, spec.seats)
            .set(Event::kind, spec.kind)
            .set(Event::room, spec.room.map(str::to_owned))
            .set(Event::contact, spec.contact)
            .set(Event::terms, spec.terms)
            .set(Event::starts_at, now)
            .set(Event::ends_at, now + chrono::TimeDelta::hours(spec.hours))
    }};
}

async fn guide_page(db: &Db) -> Result<()> {
    // `valid?`: every rule but `unique`, nothing sent.
    good!(db).validate().unwrap();

    // Each rule fails with its own typed kind, and `errors` names the column.
    let bad = good!(
        db,
        Spec {
            title: "ab",
            seats: 0,
            kind: "party",
            room: Some("lounge"),
            contact: "not-an-address",
            terms: false,
            ..Spec::ok()
        }
    )
    .validate()
    .unwrap_err();
    assert_eq!(
        kinds_in(&bad, Event::title),
        [ErrorKind::TooShort { count: 3 }]
    );
    assert_eq!(
        kinds_in(&bad, Event::seats),
        [ErrorKind::GreaterThanOrEqualTo { count: "1".into() }]
    );
    assert_eq!(kinds_in(&bad, Event::kind), [ErrorKind::Inclusion]);
    assert_eq!(kinds_in(&bad, Event::room), [ErrorKind::Invalid]);
    assert_eq!(kinds_in(&bad, Event::contact), [ErrorKind::Invalid]);
    assert_eq!(kinds_in(&bad, Event::terms), [ErrorKind::Custom]);
    let errors = &bad;
    assert_eq!(
        errors.on(Event::terms).collect::<Vec<_>>(),
        ["must be accepted"]
    );
    assert!(errors
        .full_messages()
        .contains(&"Title is too short (minimum is 3 characters)".to_owned()));

    // A rule over two columns, added by the chain's `validate`.
    let backwards = good!(
        db,
        Spec {
            hours: -1,
            ..Spec::ok()
        }
    )
    .validate();
    assert_eq!(
        backwards
            .unwrap_err()
            .on(Event::ends_at)
            .collect::<Vec<_>>(),
        ["must be after starts_at"]
    );

    // A write validates before any statement; nothing was stored.
    let blank = good!(
        db,
        Spec {
            title: "",
            ..Spec::ok()
        }
    )
    .create()
    .on(db)
    .await;
    assert!(matches!(blank, Err(Error::Validation(_))), "{blank:?}");
    assert_eq!(Event::count().on(db).await?, 0);

    // `unique` is a SELECT, so it runs in the write (or `validate_with`), case-insensitively.
    let first = good!(db).create().on(db).await?;
    let again = good!(
        db,
        Spec {
            slug: "RUST-NIGHT",
            ..Spec::ok()
        }
    )
    .validate_with()
    .on(db)
    .await
    .unwrap_err();
    assert_eq!(kinds(&again, Event::slug), [ErrorKind::Taken]);
    let Error::Validation(taken) = &again else {
        panic!("not a validation error");
    };
    assert_eq!(
        taken.on(Event::slug).collect::<Vec<_>>(),
        ["is already booked"]
    );

    // A rule limited to updates does not run on create (`good!` set no note), and does on
    // update, which validates the whole merged record (D1850): clearing the note fails, and so
    // does changing another column while the stored note is blank.
    let cleared = first
        .clone()
        .change()
        .set(Event::note, None)
        .update()
        .on(db)
        .await
        .unwrap_err();
    assert_eq!(kinds(&cleared, Event::note), [ErrorKind::Blank]);
    let reseated = first
        .clone()
        .change()
        .set(Event::seats, 41)
        .update()
        .on(db)
        .await
        .unwrap_err();
    assert_eq!(kinds(&reseated, Event::note), [ErrorKind::Blank]);
    let reseated = first
        .clone()
        .change()
        .set(Event::seats, 41)
        .set(Event::note, "room A")
        .update()
        .on(db)
        .await?;
    assert_eq!(reseated.seats, 41);
    let noted = reseated
        .clone()
        .change()
        .set(Event::note, "moved to room B")
        .update()
        .on(db)
        .await?;
    assert_eq!(noted.note.as_deref(), Some("moved to room B"));

    // `save(validate: false)`.
    let skipped = good!(
        db,
        Spec {
            slug: "skipped",
            title: "x",
            ..Spec::ok()
        }
    )
    .skip_validation()
    .create()
    .on(db)
    .await?;
    assert_eq!(skipped.title, "x");
    Ok(())
}

#[tokio::test]
async fn validations_rules_contexts_and_chain() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    for statement in SQLITE_DDL {
        raw::execute(statement).run().on(&db).await?;
    }
    guide_page(&db).await?;
    if let Ok(url) = crate::common::pg_test_url() {
        let db = Db::connect(&url).await?;
        for statement in POSTGRES_DDL {
            raw::execute(statement).run().on(&db).await?;
        }
        guide_page(&db).await?;
        raw::execute("DROP TABLE fva_events").run().on(&db).await?;
    }
    Ok(())
}
