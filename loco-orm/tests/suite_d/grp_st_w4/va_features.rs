//! Model-level validation (`#[model(validate = f)]`), the single-row `update`
//! path, association validation, a generated `Uuid` key. SQLite always, Postgres when
//! `ORM_PG_URL` is set. `docs/guide/querying.md` §121 is `guide_model_validate`, `associated_validation` and `generated_uuid_key`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use loco_orm::error::{ErrorKind, ValidationErrors};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::validate::Validator;
use loco_orm::{Destroy, Graph};

/// A booking: the end must come after the start (a rule over two columns), a closed shop takes
/// none (`base`), and a new booking may not start in the past (`on = create`).
#[model(
    table_name = "va_bookings",
    validate = ends_after_start,
    validate(with = not_in_the_past, on = create)
)]
pub struct Booking {
    pub id: Id<Booking>,
    pub shop: String,
    pub starts: i64,
    pub ends: i64,
    #[validate(length(minimum = 2), allow_nil)]
    pub note: Option<String>,
}

fn ends_after_start(v: &Validator<'_, Booking>) {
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

fn not_in_the_past(v: &Validator<'_, Booking>) {
    if v.get(Booking::starts).is_some_and(|s| s < 0) {
        v.error_kind(Booking::starts, ErrorKind::Invalid);
    }
}

/// A `Uuid` primary key the application generates (`#[column(generate = f)]` on a key).
#[model(table_name = "va_notes")]
pub struct Note {
    #[primary_key]
    #[column(generate = Uuid::new_v4)]
    pub id: Uuid,
    pub body: String,
}

#[model(table_name = "va_owners")]
#[has_many(items: Item)]
pub struct Owner {
    pub id: Id<Owner>,
    pub name: String,
}

#[model(table_name = "va_items")]
#[belongs_to(owner: Owner)]
pub struct Item {
    pub id: Id<Item>,
    pub owner_id: Id<Owner>,
    #[validate(presence)]
    pub label: String,
}

/// `validates_uniqueness_of :title, conditions: -> { where(approved: true) }`: only approved
/// rows count, whatever the new row's own `approved`.
#[model(table_name = "va_topics")]
pub struct Topic {
    pub id: Id<Topic>,
    #[validate(uniqueness(conditions = approved_only))]
    pub title: String,
    pub approved: bool,
}

fn approved_only(_: &Draft<'_, Topic>) -> Cond<Topic> {
    Topic::approved.eq(true)
}

const SQLITE_DDL: [&str; 5] = [
    "CREATE TABLE va_topics (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL, \
     approved INTEGER NOT NULL)",
    "CREATE TABLE va_owners (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE va_items (id INTEGER PRIMARY KEY AUTOINCREMENT, owner_id INTEGER NOT NULL, \
     label TEXT NOT NULL)",
    "CREATE TABLE va_notes (id TEXT PRIMARY KEY, body TEXT NOT NULL)",
    "CREATE TABLE va_bookings (id INTEGER PRIMARY KEY AUTOINCREMENT, shop TEXT NOT NULL, \
     starts INTEGER NOT NULL, ends INTEGER NOT NULL, note TEXT)",
];

const POSTGRES_DDL: [&str; 10] = [
    "DROP TABLE IF EXISTS va_topics",
    "CREATE TABLE va_topics (id bigserial PRIMARY KEY, title text NOT NULL, approved boolean NOT NULL)",
    "DROP TABLE IF EXISTS va_items",
    "DROP TABLE IF EXISTS va_owners",
    "CREATE TABLE va_owners (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE va_items (id bigserial PRIMARY KEY, owner_id bigint NOT NULL, label text NOT NULL)",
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
        Booking::new()
            .set(Booking::shop, "open")
            .set(Booking::starts, $starts)
            .set(Booking::ends, $ends)
    };
}

/// Rails `validate :ends_after_start`, `errors.add(:base, ..)`, `valid?`.
async fn guide_model_validate(db: &Db) -> Result<()> {
    let bad = booking!(5, 5).create().on(db).await.unwrap_err();
    assert_eq!(on(&bad, Booking::ends), vec!["must be after the start"]);
    assert_eq!(full(&bad), vec!["Ends must be after the start"]);
    let closed = Booking::new()
        .set(Booking::shop, "closed")
        .set(Booking::starts, 1)
        .set(Booking::ends, 2)
        .create()
        .on(db)
        .await
        .unwrap_err();
    assert_eq!(full(&closed), vec!["the shop is closed"]);
    assert!(booking!(1, 2).validate().is_ok());
    Ok(())
}

/// A generated `Uuid` key is filled before the INSERT (run with `ORM_PG_URL` for the Postgres `uuid` column) by `create`, `insert_all` and `upsert`;
/// a key the caller gives is kept.
async fn generated_uuid_key(db: &Db) -> Result<()> {
    let a = Note::new().set(Note::body, "a").create().on(db).await?;
    assert_ne!(a.id, Uuid::nil());
    assert_eq!(Note::find(a.id).on(db).await?.body, "a");
    let given = Uuid::from_u128(7);
    let b = Note::new()
        .set(Note::id, given)
        .set(Note::body, "b")
        .create()
        .on(db)
        .await?;
    assert_eq!(b.id, given);
    let many = Note::insert_all([
        Note::new().set(Note::body, "c"),
        Note::new().set(Note::body, "d"),
    ])
    .returning()
    .on(db)
    .await?;
    assert_ne!(many[0].id, many[1].id);
    assert_ne!(many[0].id, Uuid::nil());
    Note::upsert(Note::new().set(Note::body, "e"))
        .on_conflict(Note::id)
        .ignore()
        .run()
        .on(db)
        .await?;
    assert_eq!(Note::query().count().on(db).await?, 5);
    Ok(())
}

/// A stored record that fails a rule is `valid()`-checked in full, and a validator files
/// `is invalid` under the relation (Rails `validates_associated`).
async fn associated_validation(db: &Db) -> Result<()> {
    let ok = booking!(1, 9).create().on(db).await?;
    assert!(ok.valid_without_queries().is_ok());
    // Written around the rules, then read back: only a full check sees it.
    let bad = booking!(1, 9)
        .set(Booking::note, "x")
        .skip_validation()
        .create()
        .on(db)
        .await?;
    // Rails validates the whole record on every save: a changeset checks the stored values it leaves
    // alone too, so the short note fails an update of another column.
    let changed = bad.change().set(Booking::shop, "s").validate().unwrap_err();
    assert_eq!(
        changed.on(Booking::note).collect::<Vec<_>>(),
        ["is too short (minimum is 2 characters)"]
    );
    let errors = bad.valid_without_queries().unwrap_err();
    assert_eq!(
        errors.on(Booking::note).collect::<Vec<_>>(),
        ["is too short (minimum is 2 characters)"]
    );
    // `validates_associated :items`: every item is validated, one `is invalid` on the owner.
    let items = [
        Item::new()
            .set(Item::owner_id, Id::new(1))
            .set(Item::label, "fine"),
        Item::new()
            .set(Item::owner_id, Id::new(1))
            .set(Item::label, " "),
        Item::new()
            .set(Item::owner_id, Id::new(1))
            .set(Item::label, ""),
    ];
    let results: Vec<_> = items.iter().map(loco_orm::Build::validate).collect();
    assert_eq!(
        results
            .iter()
            .map(|r| r
                .as_ref()
                .err()
                .map_or(0, loco_orm::error::ValidationErrors::len))
            .collect::<Vec<_>>(),
        [0, 1, 1]
    );
    let mut owner = ValidationErrors::new();
    owner.associated(Owner::items, results.clone());
    assert_eq!(
        owner.on_relation(Owner::items).collect::<Vec<_>>(),
        ["is invalid"]
    );
    let mut custom = ValidationErrors::new();
    custom.associated_with(Owner::items, results, "has bad items");
    assert_eq!(
        custom.on_relation(Owner::items).collect::<Vec<_>>(),
        ["has bad items"]
    );
    // `validates_size_of :items, within: 1..2`.
    for (len, expected) in [
        (0, Some(ErrorKind::TooShort { count: 1 })),
        (1, None),
        (2, None),
        (3, Some(ErrorKind::TooLong { count: 2 })),
    ] {
        let mut sized = ValidationErrors::new();
        sized.size_of(Owner::items, len, Some(1), Some(2));
        assert_eq!(
            sized.details().next().map(|(_, k, _)| k.clone()),
            expected,
            "len {len}"
        );
    }
    // `validators` / `validators_on`, and `RecordInvalid#message`.
    assert_eq!(Item::validators().len(), 1);
    assert_eq!(Item::validators_on(Item::label).len(), 1);
    assert_eq!(Item::validators_on(Item::owner_id).len(), 0);
    assert_eq!(Booking::validators().len(), 1);
    let mut two = ValidationErrors::new();
    two.add_kind(Item::label, ErrorKind::Invalid);
    two.add_kind(Item::label, ErrorKind::Blank);
    assert_eq!(
        two.record_invalid_message(),
        "Validation failed: Label is invalid, Label can't be blank"
    );
    let mut clean = ValidationErrors::new();
    clean.associated(Owner::items, [items[0].validate()]);
    assert!(clean.is_empty());
    Ok(())
}

/// `unique(conditions = f)`: the rows that count are those the condition selects.
async fn unique_conditions(db: &Db) -> Result<()> {
    Topic::new()
        .set(Topic::title, "I'm a topic")
        .set(Topic::approved, true)
        .create()
        .on(db)
        .await?;
    Topic::new()
        .set(Topic::title, "I'm an unapproved topic")
        .set(Topic::approved, false)
        .create()
        .on(db)
        .await?;
    let taken = Topic::new()
        .set(Topic::title, "I'm a topic")
        .set(Topic::approved, true);
    assert!(taken.validate_with().on(db).await.is_err());
    let unapproved = Topic::new()
        .set(Topic::title, "I'm an unapproved topic")
        .set(Topic::approved, false);
    assert!(unapproved.validate_with().on(db).await.is_ok());
    // The condition is the rule's, not the new row's: an unapproved duplicate of an approved
    // title is still taken.
    let dup = Topic::new()
        .set(Topic::title, "I'm a topic")
        .set(Topic::approved, false);
    assert!(dup.validate_with().on(db).await.is_err());
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    generated_uuid_key(db).await?;
    associated_validation(db).await?;
    unique_conditions(db).await?;
    guide_model_validate(db).await?;
    // Field rules and the model-level validator both report, field rules first.
    let both = booking!(3, 1)
        .set(Booking::note, "x")
        .create()
        .on(db)
        .await
        .unwrap_err();
    assert_eq!(
        full(&both),
        vec![
            "Note is too short (minimum is 2 characters)",
            "Ends must be after the start"
        ]
    );
    // `on = create`: the past is refused on a create only.
    let past = booking!(-4, 1).create().on(db).await.unwrap_err();
    assert_eq!(on(&past, Booking::starts), vec!["is invalid"]);
    let ok = booking!(1, 9).create().on(db).await?;
    let moved = ok
        .clone()
        .change()
        .set(Booking::starts, -4)
        .update()
        .on(db)
        .await?;
    assert_eq!(moved.starts, -4);
    // Update: the validator sees the stored row with the changeset applied, so changing
    // only `ends` is checked against the stored `starts`; unrelated updates run it too.
    let err = moved
        .clone()
        .change()
        .set(Booking::ends, -10)
        .update()
        .on(db)
        .await
        .unwrap_err();
    assert_eq!(on(&err, Booking::ends), vec!["must be after the start"]);
    assert_eq!(Booking::find(moved.id).on(db).await?.ends, 9);
    assert!(moved
        .clone()
        .change()
        .set(Booking::note, "ok")
        .validate()
        .is_ok());
    assert!(moved
        .clone()
        .change()
        .set(Booking::ends, -9)
        .validate()
        .is_err());
    assert!(moved
        .clone()
        .change()
        .set(Booking::ends, -9)
        .validate_with()
        .on(db)
        .await
        .is_err());
    // `skip_validation` skips the model-level validator too.
    let skipped = moved
        .change()
        .set(Booking::ends, -10)
        .skip_validation()
        .update()
        .on(db)
        .await?;
    assert_eq!(skipped.ends, -10);
    let base = Booking::query().count().on(db).await?;
    // `insert_all` checks every row before the first statement.
    let rows = [booking!(1, 2), booking!(4, 4)];
    let result = db
        .transaction(async |tx| Booking::insert_all(rows).run().on(tx).await)
        .await;
    assert!(matches!(result, Err(Error::Validation(_))));
    assert_eq!(Booking::query().count().on(db).await?, base);
    // `upsert` and `upsert_all`.
    let up = Booking::upsert(booking!(7, 7))
        .on_conflict(Booking::id)
        .ignore()
        .run()
        .on(db)
        .await;
    assert!(matches!(up, Err(Error::Validation(_))));
    let up = Booking::upsert_all([booking!(7, 8), booking!(9, 9)])
        .on_conflict(Booking::id)
        .ignore()
        .run()
        .on(db)
        .await;
    assert!(matches!(up, Err(Error::Validation(_))));
    assert_eq!(Booking::query().count().on(db).await?, base);
    // Positive cases write, and a reload shows the rows.
    let rows = [booking!(10, 11), booking!(12, 13)];
    db.transaction(async |tx| Booking::insert_all(rows).run().on(tx).await)
        .await?;
    assert_eq!(
        Booking::filter(Booking::starts.eq(12))
            .first()
            .on(db)
            .await?
            .map(|b| b.ends),
        Some(13)
    );
    Booking::upsert(booking!(20, 21))
        .on_conflict(Booking::id)
        .ignore()
        .run()
        .on(db)
        .await?;
    assert_eq!(
        Booking::filter(Booking::starts.eq(20))
            .first()
            .on(db)
            .await?
            .map(|b| b.ends),
        Some(21)
    );
    Booking::upsert_all([booking!(30, 31), booking!(40, 41)])
        .on_conflict(Booking::id)
        .ignore()
        .run()
        .on(db)
        .await?;
    assert_eq!(Booking::query().count().on(db).await?, base + 5);
    assert_eq!(
        Booking::filter(Booking::starts.eq(40))
            .first()
            .on(db)
            .await?
            .map(|b| b.ends),
        Some(41)
    );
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
        eprintln!("va_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for statement in [
        "DROP TABLE va_bookings",
        "DROP TABLE va_notes",
        "DROP TABLE va_items",
        "DROP TABLE va_owners",
        "DROP TABLE va_topics",
    ] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}

/// `%{attribute}` / `%{count}` in `message = ".."`, human names and the typed message catalog.
#[allow(
    clippy::literal_string_with_formatting_args,
    reason = "the `%{..}` and `{port}` placeholders are literal templates, not format arguments"
)]
#[test]
fn messages_and_human_names() {
    use loco_orm::messages::{HumanColumn, HumanName, Messages};
    assert_eq!(Booking::human_name(), "Booking");
    assert_eq!(Item::human_name(), "Item");
    assert_eq!(Booking::note.human_name(), "Note");
    assert_eq!(Item::owner_id.human_name(), "Owner");
    assert_eq!(
        loco_orm::messages::humanize("PriceEstimate"),
        "Price estimate"
    );
    assert_eq!(loco_orm::messages::humanize("author_name"), "Author name");
    let mut errors = ValidationErrors::new();
    errors.add_kind_with(
        Booking::note,
        ErrorKind::TooShort { count: 2 },
        "%{attribute} needs %{count} at least",
    );
    assert_eq!(
        errors.on(Booking::note).collect::<Vec<_>>(),
        ["Note needs 2 at least"]
    );

    // Resolution order: attribute, model, record-wide, global, built-in.
    let taken = ErrorKind::Taken;
    let value = Some("title");
    let plain = Messages::new();
    assert_eq!(
        plain.generate_message(Topic::title, &taken, None, value),
        "has already been taken"
    );
    assert_eq!(
        plain.generate_message(Topic::title, &taken, Some("custom message %{value}"), value),
        "custom message title"
    );
    let global = Messages::new().default_message(&taken, "global taken");
    assert_eq!(
        global.generate_message(Topic::title, &taken, None, value),
        "global taken"
    );
    let record = global.message(&taken, "record taken");
    assert_eq!(
        record.generate_message(Topic::title, &taken, None, value),
        "record taken"
    );
    let model = record.model_message::<Topic>(&taken, "model taken");
    assert_eq!(
        model.generate_message(Topic::title, &taken, None, value),
        "model taken"
    );
    let attribute = model.attribute_message(Topic::title, &taken, "attribute taken %{attribute}");
    assert_eq!(
        attribute.generate_message(Topic::title, &taken, None, value),
        "attribute taken Title"
    );
    // Another model and another column fall back down the chain.
    assert_eq!(
        attribute.generate_message(Item::label, &taken, None, value),
        "record taken"
    );
    assert_eq!(
        attribute.generate_message(Topic::approved, &taken, None, value),
        "model taken"
    );

    // `translate` rewrites built-in messages, keeps a rule's own, and `attribute_name` renames.
    let mut errs = ValidationErrors::new();
    errs.add_kind(Topic::title, taken.clone());
    errs.add_kind_with(Topic::approved, taken, "mine");
    let rewritten = attribute.translate::<Topic>(&errs);
    assert_eq!(
        rewritten.on(Topic::title).collect::<Vec<_>>(),
        ["attribute taken Title"]
    );
    assert_eq!(rewritten.on(Topic::approved).collect::<Vec<_>>(), ["mine"]);
    // A rule's own message is kept even when it equals the built-in text, and `translate` names
    // attributes the way `generate_message` does.
    let mut same = ValidationErrors::new();
    same.add_kind_with(Topic::title, ErrorKind::Taken, "has already been taken");
    same.add_kind(Topic::approved, ErrorKind::Taken);
    let renamed = Messages::new()
        .default_message(&ErrorKind::Taken, "%{attribute} is used")
        .attribute_name(Topic::approved, "active flag");
    let out = renamed.translate::<Topic>(&same);
    assert_eq!(
        out.on(Topic::title).collect::<Vec<_>>(),
        ["has already been taken"]
    );
    assert_eq!(
        out.on(Topic::approved).collect::<Vec<_>>(),
        ["active flag is used"]
    );
    let named = Messages::new().attribute_name(Topic::title, "headline");
    assert_eq!(named.human_attribute_name(Topic::title), "headline");
    assert_eq!(
        Messages::new()
            .record_invalid("fallback message")
            .record_invalid_message(&errs),
        "fallback message"
    );
    assert_eq!(
        Messages::new().record_invalid_message(&errs),
        errs.record_invalid_message()
    );
}

/// `validates_associated` and `validates_size_of` declared on the relation, checked over the
/// children the owner holds.
#[model(table_name = "va_teams")]
#[has_many(members: Member, size(min = 1, max = 2))]
#[has_many(guests: Member, foreign_key = team_id, validate = false)]
pub struct Team {
    pub id: Id<Team>,
    #[validate(presence)]
    pub name: String,
}

#[model(table_name = "va_members")]
#[belongs_to(team: Team, validate)]
pub struct Member {
    pub id: Id<Member>,
    pub team_id: Id<Team>,
    #[validate(presence)]
    pub nick: String,
}

#[tokio::test]
async fn declarative_children() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    raw::execute(
        "CREATE TABLE va_teams (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    )
    .run()
    .on(&db)
    .await?;
    raw::execute(
        "CREATE TABLE va_members (id INTEGER PRIMARY KEY AUTOINCREMENT, team_id INTEGER NOT NULL, nick TEXT NOT NULL)",
    )
    .run().on(&db)
    .await?;
    let red = Team::new().set(Team::name, "red");
    let team = red.skip_validation().create().on(&db).await?;
    let member = |nick: &str| {
        Member::new()
            .set(Member::team_id, team.id)
            .set(Member::nick, nick)
    };
    let kinds = |result: Result<(), ValidationErrors>| -> Vec<(String, ErrorKind)> {
        result
            .err()
            .map(|e| {
                e.details()
                    .map(|(n, k, _)| (n.to_owned(), k.clone()))
                    .collect()
            })
            .unwrap_or_default()
    };
    // `size(min = 1, max = 2)`: none and too many fail under the relation.
    let one = [member("x")];
    let no_members = &one[..0];
    assert_eq!(
        kinds(team.valid_with(Team::members.holding(no_members))),
        [("members".to_owned(), ErrorKind::TooShort { count: 1 })]
    );
    assert!(team
        .valid_with(Team::members.holding(&[member("ann")]))
        .is_ok());
    assert_eq!(
        kinds(team.valid_with(Team::members.holding(&[member("a"), member("b"), member("c")]))),
        [("members".to_owned(), ErrorKind::TooLong { count: 2 })]
    );
    // A has_many validates its children by default: one blank child is one `is invalid`.
    assert_eq!(
        kinds(team.valid_with(Team::members.holding(&[member("ann"), member(" ")]))),
        [("members".to_owned(), ErrorKind::Invalid)]
    );
    // `validate = false` skips them; the owner's own rules still run.
    assert!(team
        .valid_with(Team::guests.holding(&[member(" ")]))
        .is_ok());
    // A graph checks `size(..)` over what is attached, with the rest of its validation.
    let graph = Graph::create(Team::new().set(Team::name, "blue"))
        .has_many(Team::members, member("a"))
        .has_many(Team::members, member("b"))
        .has_many(Team::members, member("c"));
    assert_eq!(
        graph
            .validate()
            .unwrap_err()
            .kinds_on_relation(Team::members)
            .cloned()
            .collect::<Vec<_>>(),
        [ErrorKind::TooLong { count: 2 }]
    );
    // A record marked for destruction does not count: two new plus one marked is two (within
    // `1..=2`), and the only child being marked leaves none (`min = 1`).
    let stored = member("zed").create().on(&db).await?;
    let marked = Graph::create(Team::new().set(Team::name, "green"))
        .has_many(Team::members, member("a"))
        .has_many(Team::members, member("b"))
        .has_many(Team::members, Destroy(stored.clone()));
    assert!(marked.validate().is_ok());
    let all_marked =
        Graph::create(Team::new().set(Team::name, "grey")).has_many(Team::members, Destroy(stored));
    assert_eq!(
        all_marked
            .validate()
            .unwrap_err()
            .kinds_on_relation(Team::members)
            .cloned()
            .collect::<Vec<_>>(),
        [ErrorKind::TooShort { count: 1 }]
    );
    Ok(())
}
