//! Record-level persistence features. `Query::readonly()` rows that cannot be
//! written, `#[column(normalize = f)]`, `#[column(secure_token)]` with `regenerate`, `touch_at`
//! and `touch_later`. SQL snapshots run for both dialects; behaviour runs on SQLite always and on
//! Postgres when `ORM_PG_URL` is set. `docs/guide/querying.md` §119 is `guide_record_page`.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use loco_orm::prelude::*;
use loco_orm::query::ReadonlyQuery;
use loco_orm::{raw, secure_token, Compare, Cond, ConnectOptions, Dialect, FixedClock, Text};

fn at(text: &str) -> Timestamp {
    text.parse().unwrap()
}

async fn connect(url: &str) -> Result<Db> {
    Db::connect_with(ConnectOptions::new(url).clock(FixedClock(at("2026-01-01T00:00:00Z")))).await
}

/// `normalizes :name, with: -> name { name.presence&.titlecase }`.
#[allow(
    clippy::needless_pass_by_value,
    reason = "the signature matches its callers, which pass owned values"
)]
fn titlecase(name: String) -> Option<String> {
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    Some(
        name.split(' ')
            .map(|word| {
                let mut chars = word.chars();
                chars.next().map_or_else(String::new, |first| {
                    first.to_uppercase().collect::<String>() + &chars.as_str().to_lowercase()
                })
            })
            .collect::<Vec<_>>()
            .join(" "),
    )
}

/// `normalizes :code, with: -> code { code.strip.upcase }`.
#[allow(
    clippy::needless_pass_by_value,
    reason = "the signature matches its callers, which pass owned values"
)]
fn shout(code: String) -> String {
    code.trim().to_uppercase()
}

#[model(table_name = "rr_widgets")]
pub struct Widget {
    pub id: Id<Widget>,
    #[column(normalize = titlecase)]
    pub name: Option<String>,
    #[column(normalize = shout)]
    pub code: String,
    #[column(secure_token)]
    pub token: String,
    #[column(secure_token(length = 36))]
    pub auth_token: String,
    pub updated_at: Timestamp,
    pub created_at: Timestamp,
}

/// `Pet.attr_accessor(:nickname); validates_length_of(:nickname, minimum: 1)`.
#[model(table_name = "rr_pets")]
#[has_many(toys: Toy, foreign_key = pet_id)]
#[has_many(frozen_toys: Toy, foreign_key = pet_id, readonly)]
pub struct Pet {
    pub id: Id<Pet>,
    #[validate(length(minimum = 1))]
    pub name: String,
    #[transient]
    #[validate(length(minimum = 1))]
    pub nickname: String,
}

#[model(table_name = "rr_toys")]
#[belongs_to(pet: Pet, readonly)]
pub struct Toy {
    pub id: Id<Toy>,
    pub pet_id: Id<Pet>,
    pub name: String,
}

const SQLITE_DDL: [&str; 3] = [
    "CREATE TABLE rr_toys (id INTEGER PRIMARY KEY AUTOINCREMENT, pet_id INTEGER NOT NULL, name TEXT NOT NULL)",
    "CREATE TABLE rr_pets (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE rr_widgets (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     name TEXT, code TEXT NOT NULL, token TEXT NOT NULL, auth_token TEXT NOT NULL, \
     updated_at DATETIME NOT NULL, created_at DATETIME NOT NULL)",
];

const POSTGRES_DDL: [&str; 6] = [
    "DROP TABLE IF EXISTS rr_toys",
    "CREATE TABLE rr_toys (id bigserial PRIMARY KEY, pet_id bigint NOT NULL, name text NOT NULL)",
    "DROP TABLE IF EXISTS rr_pets",
    "CREATE TABLE rr_pets (id bigserial PRIMARY KEY, name text NOT NULL)",
    "DROP TABLE IF EXISTS rr_widgets",
    "CREATE TABLE rr_widgets (id bigserial PRIMARY KEY, name text, code text NOT NULL, \
     token text NOT NULL, auth_token text NOT NULL, \
     updated_at timestamptz NOT NULL, created_at timestamptz NOT NULL)",
];

#[track_caller]
fn snap(name: &str, build: impl Fn(Dialect) -> Result<String>, sqlite: &str, postgres: &str) {
    let [s, p] = [Dialect::Sqlite, Dialect::Postgres].map(|d| match build(d) {
        Ok(text) => text,
        Err(other) => format!("error: {other}"),
    });
    assert!(
        s == sqlite && p == postgres,
        "{name}\n  sqlite:   {s}\n  postgres: {p}"
    );
}

#[test]
fn a_readonly_query_sends_the_plain_select() {
    let columns = r#""rr_widgets"."id", "rr_widgets"."name", "rr_widgets"."code", "rr_widgets"."token", "rr_widgets"."auth_token", "rr_widgets"."updated_at", "rr_widgets"."created_at""#;
    let plain = format!(r#"SELECT {columns} FROM "rr_widgets""#);
    snap(
        "readonly",
        |d| Widget::query().readonly().to_sql(d),
        &plain,
        &plain,
    );
    snap(
        "writable again",
        |d| Widget::query().readonly().writable().to_sql(d),
        &plain,
        &plain,
    );
}

/// `Widget.where(..).merge(Widget.readonly)` and the other way round.
#[test]
fn merging_a_readonly_query_gives_a_readonly_query() {
    let named = || Widget::filter(Widget::name.eq("a"));
    let merged: ReadonlyQuery<Widget> = named().merge(Widget::query().readonly());
    assert_eq!(merged.readonly_value(), Some(true));
    let kept: ReadonlyQuery<Widget> = Widget::query().readonly().merge(named());
    let both: ReadonlyQuery<Widget> = Widget::query().readonly().merge(named().readonly());
    for query in [merged, kept, both] {
        let sql = query.to_sql(Dialect::Sqlite).unwrap();
        assert!(sql.ends_with(r#"WHERE "rr_widgets"."name" = ?"#), "{sql}");
    }
}

#[test]
fn a_secure_token_is_base58_of_its_length() {
    let token = secure_token::<24>();
    assert_eq!(token.len(), 24);
    assert!(token
        .chars()
        .all(|c| c.is_ascii_alphanumeric() && !"0OIl".contains(c)));
    assert_eq!(secure_token::<36>().len(), 36);
    assert_ne!(secure_token::<24>(), secure_token::<24>());
}

async fn seed(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    Ok(())
}

/// The guide page: readonly rows, normalized writes, secure tokens, deferred touches.
/// The guide page, in four steps: one async fn for all of it has a future that overflows a test
/// thread's stack in a debug build, so each step is its own boxed future.
async fn guide_record_page(db: &Db) -> Result<()> {
    let widget = Box::pin(normalizes(db)).await?;
    let stored = Box::pin(tokens_readonly_and_touch(db, widget)).await?;
    let held = Box::pin(touch_later_marks(db, &stored)).await?;
    Box::pin(transient_and_guards(db, held, &stored)).await
}

async fn normalizes(db: &Db) -> Result<Widget> {
    // `normalizes`: create and update write the normalized value; the finder normalizes too.
    let widget = Widget::new()
        .set(Widget::name, "fly HIGH")
        .set(Widget::code, "  ab1 ")
        .create()
        .on(db)
        .await?;
    assert_eq!(widget.name.as_deref(), Some("Fly High"));
    assert_eq!(widget.code, "AB1");
    let widget = widget
        .change()
        .set(Widget::name, "fly HIGHER")
        .update()
        .on(db)
        .await?;
    assert_eq!(widget.name.as_deref(), Some("Fly Higher"));
    assert_eq!(Widget::normalize_name(""), None);
    assert_eq!(Widget::normalize_code(" x "), "X");
    let found = Widget::query()
        .filter(Widget::code.eq(" ab1"))
        .sole()
        .on(db)
        .await?;
    assert_eq!(found.id, widget.id);
    // A blank value that normalizes to nothing is `IS NULL`, in `eq`, `ne` and `in_list`.
    for d in [Dialect::Sqlite, Dialect::Postgres] {
        assert_eq!(
            Widget::filter(Widget::name.eq("")).to_sql(d)?,
            Widget::filter(Widget::name.is_null()).to_sql(d)?
        );
        assert_eq!(
            Widget::filter(Widget::name.ne(" ")).to_sql(d)?,
            Widget::filter(Widget::name.is_not_null()).to_sql(d)?
        );
        assert!(Widget::filter(Widget::name.in_list(["fly higher", ""]))
            .to_sql(d)?
            .contains("IS NULL"));
    }
    let by_name = Widget::query()
        .filter(Widget::name.eq("FLY higher"))
        .sole()
        .on(db)
        .await?;
    assert_eq!(by_name.id, widget.id);
    // Every predicate takes the value through the normalizer: `ne`, `not_in_list`, `gt`, `ge`,
    // `lt`, `le`, `between`, `like`, `not_like`.
    let shouted = Widget::normalize_code("  bb ");
    assert_eq!(shouted, "BB");
    for d in [Dialect::Sqlite, Dialect::Postgres] {
        let same = |a: Cond<_>, b: Cond<_>| {
            assert_eq!(
                Widget::filter(a).to_sql(d).unwrap(),
                Widget::filter(b).to_sql(d).unwrap()
            );
        };
        same(
            Widget::code.ne(" bb "),
            Compare::ne(Widget::code, "BB".to_owned()),
        );
        same(
            Widget::code.gt(" bb "),
            Compare::gt(Widget::code, "BB".to_owned()),
        );
        same(
            Widget::code.ge(" bb "),
            Compare::ge(Widget::code, "BB".to_owned()),
        );
        same(
            Widget::code.lt(" bb "),
            Compare::lt(Widget::code, "BB".to_owned()),
        );
        same(
            Widget::code.le(" bb "),
            Compare::le(Widget::code, "BB".to_owned()),
        );
        same(
            Widget::code.between(" aa ", " cc "),
            Compare::between(Widget::code, "AA".to_owned(), "CC".to_owned()),
        );
        same(
            Widget::code.not_in_list([" aa ", "bb"]),
            Compare::not_in_list(Widget::code, ["AA".to_owned(), "BB".to_owned()]),
        );
        same(
            Widget::code.like(" b% "),
            Text::like(Widget::code, "B%".to_owned()),
        );
        same(
            Widget::code.not_like(" b% "),
            Text::not_like(Widget::code, "B%".to_owned()),
        );
    }
    // A nullable column's blank value compares with NULL: `gt("")` matches no row.
    assert_eq!(
        Widget::filter(Widget::name.gt("  ")).count().on(db).await?,
        0
    );
    // Bulk writes normalize too.
    let n = Widget::filter(Widget::id.eq(widget.id))
        .change()
        .set(Widget::name, " bulk NAME ")
        .update_all()
        .on(db)
        .await?;
    assert_eq!(n, 1);
    assert_eq!(
        widget.reload().on(db).await?.name.as_deref(),
        Some("Bulk Name")
    );
    let widget = widget
        .reload()
        .on(db)
        .await?
        .change()
        .set(Widget::name, "fly HIGHER")
        .update()
        .on(db)
        .await?;
    Widget::insert_all([Widget::new().set(Widget::code, " bulk ")])
        .run()
        .on(db)
        .await?;
    let bulk = Widget::query()
        .filter(Widget::code.eq("BULK"))
        .sole()
        .on(db)
        .await?;
    assert_eq!(bulk.code, "BULK");
    bulk.destroy().on(db).await?;
    Ok(widget)
}

async fn tokens_readonly_and_touch(db: &Db, widget: Widget) -> Result<Widget> {
    // `has_secure_token`: generated on create, kept when given, replaced by `regenerate`.
    assert_eq!(widget.token.len(), 24);
    assert_eq!(widget.auth_token.len(), 36);
    let custom = Widget::new()
        .set(Widget::code, "c")
        .set(Widget::token, "custom-secure-token")
        .create()
        .on(db)
        .await?;
    assert_eq!(custom.token, "custom-secure-token");
    let again = widget.regenerate(Widget::token).on(db).await?;
    assert_ne!(again.token, widget.token);
    assert_eq!(again.token.len(), 24);
    assert_eq!(again.auth_token, widget.auth_token);
    assert_eq!(again.reload().on(db).await?.token, again.token);
    let again = again.regenerate(Widget::auth_token).on(db).await?;
    assert_ne!(again.auth_token, widget.auth_token);
    assert_eq!(again.auth_token.len(), 36);

    // `readonly`: the rows read, and have no write verbs (see the compile-fail probes).
    let rows = Widget::query()
        .order(Widget::id)
        .readonly()
        .all()
        .on(db)
        .await?;
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].attribute(Widget::code).as_deref(), Some("AB1"));
    let writable = rows.into_iter().next().unwrap().into_writable();
    assert_eq!(writable.code, "AB1");
    let found = Widget::query().readonly().find(widget.id).on(db).await?;
    assert_eq!(found.attribute(Widget::name), Some("Fly Higher".to_owned()));
    // `readonly(false)`.
    let plain = Widget::query()
        .readonly()
        .writable()
        .first()
        .on(db)
        .await?
        .unwrap();
    assert_eq!(plain.code, "AB1");

    // `touch(time:)`.
    let then = at("2015-02-16T00:00:00Z");
    let touched = widget.touch_at(then).on(db).await?;
    assert_eq!(touched.updated_at, then);
    assert_eq!(touched.created_at, widget.created_at);
    let touched = touched
        .touch_columns_at(Widget::created_at, then)
        .on(db)
        .await?;
    assert_eq!(touched.created_at, then);

    // `touch_later`: queued until the commit, one `UPDATE` for any number of asks.
    let tx = db.begin().await?;
    touched.touch_later().on(&tx).await?;
    touched.touch_later().on(&tx).await?;
    assert_eq!(touched.reload().on(&tx).await?.updated_at, then);
    tx.commit().await?;
    let stored = touched.reload().on(db).await?;
    assert_ne!(stored.updated_at, then);
    assert_eq!(stored.created_at, then);
    // A rolled-back transaction drops it.
    let stored = stored.touch_at(then).on(db).await?;
    let tx = db.begin().await?;
    stored
        .touch_columns_later(Widget::created_at)
        .on(&tx)
        .await?;
    tx.rollback().await?;
    assert_eq!(stored.reload().on(db).await?.updated_at, then);
    // Repeated `touch_later`s OR their columns: the second one names `created_at` too.
    let old = stored.touch_at(then).on(db).await?;
    let old = old
        .touch_columns_at(Widget::created_at, at("2014-01-01T00:00:00Z"))
        .on(db)
        .await?;
    let tx = db.begin().await?;
    old.touch_later().on(&tx).await?;
    old.touch_columns_later(Widget::created_at).on(&tx).await?;
    tx.commit().await?;
    let merged = old.reload().on(db).await?;
    assert_ne!(merged.updated_at, at("2014-01-01T00:00:00Z"));
    assert_ne!(merged.created_at, at("2014-01-01T00:00:00Z"));
    let _ = merged;
    Ok(stored)
}

async fn touch_later_marks(db: &Db, stored: &Widget) -> Result<Widget> {
    let then = at("2015-02-16T00:00:00Z");
    // A savepoint that rolls back drops what it queued, even after an earlier entry was taken by
    // an immediate touch (the marks are sequence numbers, not positions).
    let make = |code: &'static str| Widget::new().set(Widget::code, code).create().on(db);
    let (a, b, c) = (make("a").await?, make("b").await?, make("c").await?);
    let (a, b, c) = (
        a.touch_at(then).on(db).await?,
        b.touch_at(then).on(db).await?,
        c.touch_at(then).on(db).await?,
    );
    let tx = db.begin().await?;
    a.touch_later().on(&tx).await?;
    b.touch_later().on(&tx).await?;
    let sp = tx.begin_savepoint().await?;
    c.touch_later().on(&sp).await?;
    a.touch().on(&sp).await?;
    sp.rollback().await?;
    tx.commit().await?;
    // `a`'s immediate touch ran inside the savepoint and went with it; its queued entry was taken.
    assert_eq!(a.reload().on(db).await?.updated_at, then);
    let rb = b.reload().on(db).await?;
    assert_ne!(rb.updated_at, then, "b: {rb:?}");
    assert_eq!(c.reload().on(db).await?.updated_at, then);
    // A savepoint release does not send it: only the transaction's commit does.
    let held = stored.touch_at(then).on(db).await?;
    let tx = db.begin().await?;
    let sp = tx.begin_savepoint().await?;
    held.touch_later().on(&sp).await?;
    sp.commit().await?;
    assert_eq!(held.reload().on(&tx).await?.updated_at, then);
    tx.commit().await?;
    assert_ne!(held.reload().on(db).await?.updated_at, then);
    // Under a harness's fixture transaction the outermost user block is a savepoint, and its release
    // is the commit Rails' `touch_later` waits for: a depth-1 `Savepoint::commit` sends the queued
    // `UPDATE`, a release one level deeper sends nothing.
    let fixed = stored.touch_at(then).on(db).await?;
    let tx = db.begin().await?;
    tx.__fixture();
    let outer = tx.begin_savepoint().await?;
    let inner = outer.begin_savepoint().await?;
    fixed.touch_later().on(&inner).await?;
    inner.commit().await?;
    assert_eq!(fixed.reload().on(&outer).await?.updated_at, then);
    outer.commit().await?;
    assert_ne!(fixed.reload().on(&tx).await?.updated_at, then);
    tx.rollback().await?;
    Ok(held)
}

async fn transient_and_guards(db: &Db, held: Widget, stored: &Widget) -> Result<()> {
    let then = at("2015-02-16T00:00:00Z");
    // `#[transient]`: validated, never stored.
    assert_eq!(<Pet as loco_orm::Model>::COLUMNS.len(), 2);
    let pet = Pet::new()
        .set(Pet::name, "Fancy Pants")
        .set(Pet::nickname, "Fancy")
        .create()
        .on(db)
        .await?;
    assert_eq!(pet.name, "Fancy Pants");
    // The record keeps it, as in Rails; the row does not.
    assert_eq!(pet.nickname, "Fancy");
    assert_eq!(pet.reload().on(db).await?.nickname, "");
    Toy::new()
        .set(Toy::pet_id, pet.id)
        .set(Toy::name, "bone")
        .create()
        .on(db)
        .await?;
    // `has_many :frozen_toys, -> { readonly }`: the loaded rows cannot be written.
    let loaded = Pet::query()
        .includes(Pet::frozen_toys)
        .includes(Pet::toys)
        .first()
        .on(db)
        .await?
        .unwrap();
    assert_eq!(
        loaded.frozen_toys()[0].attribute(Toy::name).as_deref(),
        Some("bone")
    );
    assert_eq!(loaded.toys()[0].name, "bone");
    let toy = Toy::query()
        .includes(Toy::pet)
        .first()
        .on(db)
        .await?
        .unwrap();
    assert_eq!(
        toy.pet().attribute(Pet::name).as_deref(),
        Some("Fancy Pants")
    );
    // `related` on a readonly relation yields readonly rows; a plain one yields plain rows.
    let frozen = pet.related(Pet::frozen_toys).all().on(db).await?;
    assert_eq!(frozen[0].attribute(Toy::name).as_deref(), Some("bone"));
    assert_eq!(pet.related(Pet::toys).all().on(db).await?[0].name, "bone");
    assert!(Pet::new()
        .set(Pet::name, "Fancy Pants")
        .set(Pet::nickname, "")
        .create()
        .on(db)
        .await
        .is_err());
    assert!(pet
        .clone()
        .change()
        .set(Pet::nickname, "")
        .validate()
        .is_err());
    assert!(pet.change().set(Pet::nickname, "Fancy").validate().is_ok());
    // `no_touching`: a guard value, not a block over class state.
    let quiet = db.no_touching::<Widget>();
    assert!(quiet.no_touching_for::<Widget>());
    assert!(!db.no_touching_for::<Widget>());
    let held = held.touch_at(then).on(db).await?;
    assert_eq!(held.touch().on(&quiet).await?.updated_at, then);
    held.touch_later().on(&quiet).await?;
    assert_eq!(
        held.touch_columns(Widget::created_at)
            .on(&quiet)
            .await?
            .updated_at,
        then
    );
    assert_ne!(held.touch().on(db).await?.updated_at, then);
    // `suppress`: create and update through the guard write nothing.
    let before = Widget::query().count().on(db).await?;
    let silent = db.suppress::<Widget>();
    assert!(matches!(
        Widget::new()
            .set(Widget::code, "silent")
            .create()
            .on(&silent)
            .await,
        Err(Error::Suppressed { .. })
    ));
    assert!(matches!(
        held.clone()
            .change()
            .set(Widget::code, "silent")
            .update()
            .on(&silent)
            .await,
        Err(Error::Suppressed { .. })
    ));
    assert_eq!(Widget::query().count().on(db).await?, before);
    assert_ne!(held.reload().on(db).await?.code, "SILENT");
    Widget::new()
        .set(Widget::code, "loud")
        .create()
        .on(db)
        .await?;
    assert_eq!(Widget::query().count().on(db).await?, before + 1);
    // Outside a transaction it is `touch`.
    stored.touch_later().on(db).await?;
    assert_ne!(stored.reload().on(db).await?.updated_at, then);
    Ok(())
}

/// The guide page is one long async fn, whose future is larger than a test thread's default stack
/// in a debug build (as in `au_features`): run it on a thread with room for it.
#[test]
fn sqlite_then_postgres() -> Result<()> {
    std::thread::Builder::new()
        .stack_size(256 * 1024 * 1024)
        .spawn(|| {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("runtime")
                .block_on(sqlite_then_postgres_run())
        })
        .expect("thread")
        .join()
        .expect("the checks panicked")
}

async fn sqlite_then_postgres_run() -> Result<()> {
    let db = connect("sqlite::memory:").await?;
    seed(&db, &SQLITE_DDL).await?;
    Box::pin(guide_record_page(&db)).await?;
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("rr_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = connect(&url).await?;
    seed(&db, &POSTGRES_DDL).await?;
    Box::pin(guide_record_page(&db)).await?;
    raw::execute("DROP TABLE rr_widgets").run().on(&db).await?;
    raw::execute("DROP TABLE rr_toys").run().on(&db).await?;
    raw::execute("DROP TABLE rr_pets").run().on(&db).await?;
    Ok(())
}
