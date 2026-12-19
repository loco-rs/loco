//! Unit V1 (D102): `#[validate(uniqueness)]`, `unique(scope = ..)`, `case_insensitive`,
//! `allow_null`, and validation contexts (`on = create|update|name`). The uniqueness
//! rule queries the database on the write's own executor (so inside its transaction),
//! and leaves the record itself out on an update. SQL snapshots and behaviour run on
//! SQLite always and Postgres when `ORM_PG_URL` is set.
//! `docs/guide/querying.md` §43 is `guide_unique_and_contexts`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use std::sync::{Arc, Mutex};

use loco_orm::error::ErrorKind;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table_name = "v1_users")]
pub struct User {
    pub id: Id<User>,
    #[validate(uniqueness)]
    pub email: String,
    pub org: i64,
    #[validate(uniqueness(scope = org))]
    pub handle: String,
    #[validate(uniqueness(case_insensitive))]
    pub nick: String,
    #[validate(uniqueness(allow_null))]
    pub code: Option<String>,
    #[validate(presence, on = create)]
    pub password: Option<String>,
    #[validate(presence, on = update)]
    pub note: Option<String>,
    #[validate(presence, on = import)]
    pub source: Option<String>,
    #[validate(uniqueness(scope = (org, handle), message = "is taken here"))]
    pub badge: Option<String>,
}

const SQLITE_DDL: [&str; 1] = [
    "CREATE TABLE v1_users (id INTEGER PRIMARY KEY AUTOINCREMENT, email TEXT NOT NULL, \
     org INTEGER NOT NULL, handle TEXT NOT NULL, nick TEXT NOT NULL, code TEXT, \
     password TEXT, note TEXT, source TEXT, badge TEXT)",
];

const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS v1_users",
    "CREATE TABLE v1_users (id bigserial PRIMARY KEY, email text NOT NULL, \
     org bigint NOT NULL, handle text NOT NULL, nick text NOT NULL, code text, \
     password text, note text, source text, badge text)",
];

fn kinds(error: &Error, column: impl loco_orm::error::ErrorKey) -> Vec<ErrorKind> {
    match error {
        Error::Validation(errors) => errors.kinds_on(column).cloned().collect(),
        other => panic!("expected a validation error, got {other}"),
    }
}

type Log = Arc<Mutex<Vec<String>>>;

fn recording(db: &Db) -> Log {
    let log: Log = Arc::default();
    let sink = Arc::clone(&log);
    db.on_statement(move |event| sink.lock().unwrap().push(event.sql().to_owned()));
    log
}

fn unique_selects(log: &Log) -> Vec<String> {
    log.lock()
        .unwrap()
        .iter()
        .filter(|sql| sql.starts_with("SELECT 1") || sql.contains("LIMIT") && sql.contains("1 AS"))
        .cloned()
        .collect()
}

macro_rules! user {
    ($email:expr) => {
        user!($email, 1, $email, $email)
    };
    ($email:expr, $org:expr, $handle:expr, $nick:expr) => {
        User::new()
            .set(User::email, $email)
            .set(User::org, $org)
            .set(User::handle, $handle)
            .set(User::nick, $nick)
            .set(User::password, "secret")
    };
}

/// Uniqueness and contexts in the guide.
async fn guide_unique_and_contexts(db: &Db) -> Result<()> {
    let ann = user!("ann@example.com").create().on(db).await?;
    // A second row with the same email is `taken`, and nothing is inserted.
    let dup = user!("ann@example.com").create().on(db).await.unwrap_err();
    assert_eq!(kinds(&dup, User::email), vec![ErrorKind::Taken]);
    // Updating the record itself does not count its own row. (`on = update` presence runs on every update of a
    // persisted record, as Rails' `on: :update` does, so the note is given.)
    ann.clone()
        .change()
        .set(User::email, "ann@example.com")
        .set(User::note, "n")
        .update()
        .on(db)
        .await?;
    // `on = create` runs only on an insert; `on = update` only on an update.
    let no_note = ann
        .clone()
        .change()
        .set(User::note, " ")
        .update()
        .on(db)
        .await;
    assert_eq!(
        kinds(&no_note.unwrap_err(), User::note),
        vec![ErrorKind::Blank]
    );
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let log = recording(db);
    guide_unique_and_contexts(db).await?;
    let ann = User::query()
        .filter(User::email.eq("ann@example.com"))
        .first()
        .on(db)
        .await?
        .unwrap();

    // The SQL Rails sends: the key excluded on update, scope columns ANDed on.
    log.lock().unwrap().clear();
    let _ = ann
        .clone()
        .change()
        .set(User::handle, "ann")
        .set(User::note, "n")
        .validate_with()
        .on(db)
        .await;
    let selects = unique_selects(&log);
    assert!(
        selects
            .iter()
            .any(|sql| sql.contains(r#""v1_users"."handle" = "#)
                && sql.contains(r#""v1_users"."id" <> "#)
                && sql.contains(r#""v1_users"."org" = "#)),
        "{selects:?}"
    );

    // Scope: the same handle in another org is free, in the same org it is taken.
    user!("bob@example.com", 2, "h", "bob@example.com")
        .create()
        .on(db)
        .await?;
    let other = user!("cat@example.com", 3, "h", "cat@example.com")
        .create()
        .on(db)
        .await;
    assert!(other.is_ok());
    let same = user!("dan@example.com", 2, "h", "dan@example.com")
        .create()
        .on(db)
        .await
        .unwrap_err();
    assert_eq!(kinds(&same, User::handle), vec![ErrorKind::Taken]);

    // Case-insensitive: `Eve` collides with `eve`; the default stays case-sensitive.
    user!("eve@example.com", 1, "eve@example.com", "eve")
        .create()
        .on(db)
        .await?;
    let nick = user!("eve2@example.com", 1, "eve2@example.com", "EVE")
        .create()
        .on(db)
        .await
        .unwrap_err();
    assert_eq!(kinds(&nick, User::nick), vec![ErrorKind::Taken]);
    user!("Eve@Example.com").create().on(db).await?;

    // NULL: `allow_null` skips the check; two NULL codes both pass. A taken code fails.
    user!("n1@example.com").create().on(db).await?;
    user!("n2@example.com").create().on(db).await?;
    user!("c1@example.com")
        .set(User::code, "x")
        .create()
        .on(db)
        .await?;
    let code = user!("c2@example.com")
        .set(User::code, "x")
        .create()
        .on(db)
        .await
        .unwrap_err();
    assert_eq!(kinds(&code, User::code), vec![ErrorKind::Taken]);

    // The same badge under another scope (handle) is free.
    user!("b1@example.com", 1, "bh", "b1@example.com")
        .set(User::badge, "q")
        .create()
        .on(db)
        .await?;
    let badge = user!("b2@example.com", 1, "bh2", "b2@example.com")
        .set(User::badge, "q")
        .create()
        .on(db)
        .await;
    assert!(
        badge.is_ok(),
        "different scope handle values do not collide"
    );

    // A custom message.
    user!("m1@example.com", 1, "mh", "m1@example.com")
        .set(User::badge, "z")
        .create()
        .on(db)
        .await?;
    let taken = user!("m2@example.com", 1, "mh", "m2@example.com")
        .set(User::badge, "z")
        .create()
        .on(db)
        .await
        .unwrap_err();
    let Error::Validation(errors) = &taken else {
        panic!("not a validation error");
    };
    assert!(errors
        .full_messages()
        .iter()
        .any(|m| m.contains("is taken here")));

    // Contexts. `on = create` does not run on an update.
    let mut fresh = user!("ctx@example.com").create().on(db).await?;
    fresh = fresh
        .change()
        .set(User::password, "")
        .set(User::note, "n")
        .update()
        .on(db)
        .await?;
    assert_eq!(fresh.password.as_deref(), Some(""));
    // `on = create` runs on insert.
    let no_pw = User::new()
        .set(User::email, "pw@example.com")
        .set(User::org, 1)
        .set(User::handle, "pw")
        .set(User::nick, "pw")
        .create()
        .on(db)
        .await
        .unwrap_err();
    assert_eq!(kinds(&no_pw, User::password), vec![ErrorKind::Blank]);
    // A named context: `source` is required in `import` only.
    assert!(user!("i1@example.com").validate().is_ok());
    let import = user!("i1@example.com")
        .context(UserContext::Import)
        .validate();
    assert_eq!(
        import
            .unwrap_err()
            .kinds_on(User::source)
            .cloned()
            .collect::<Vec<_>>(),
        vec![ErrorKind::Blank]
    );
    user!("i2@example.com")
        .context(UserContext::Import)
        .set(User::source, "csv")
        .create()
        .on(db)
        .await?;
    // An update in a named context runs the plain rules, the update rules and the named.
    let upd = fresh
        .clone()
        .change()
        .set(User::source, " ")
        .context(UserContext::Import)
        .update()
        .on(db)
        .await;
    assert_eq!(
        kinds(&upd.unwrap_err(), User::source),
        vec![ErrorKind::Blank]
    );

    // skip_validation skips the uniqueness query too.
    let before = unique_selects(&log).len();
    user!("ann@example.com")
        .skip_validation()
        .create()
        .on(db)
        .await?;
    assert_eq!(
        unique_selects(&log).len(),
        before,
        "no uniqueness query ran"
    );

    // `valid()` on a stored record is the full check (Rails `valid?`): the unique rules run too,
    // leaving the record's own row out; `valid_without_queries()` cannot see the duplicate.
    let twin = User::query()
        .filter(User::email.eq("ann@example.com"))
        .order(User::id.desc())
        .first()
        .on(db)
        .await?
        .expect("the skip_validation twin");
    let sync = twin.valid_without_queries().err().unwrap_or_default();
    assert_eq!(sync.kinds_on(User::email).count(), 0);
    let found = twin.valid().on(db).await.unwrap_err();
    assert_eq!(kinds(&found, User::email), vec![ErrorKind::Taken]);
    let lone = user!("lone@example.com").create().on(db).await?;
    let own = lone.valid().on(db).await.err();
    assert!(
        own.is_none_or(|e| kinds(&e, User::email).is_empty()),
        "a record is not a duplicate of itself"
    );

    // The check runs inside the write's transaction: a duplicate made in it is seen.
    let result = db
        .transaction(async |tx| {
            user!("tx@example.com").create().on(tx).await?;
            user!("tx@example.com").create().on(tx).await
        })
        .await;
    assert!(matches!(result, Err(Error::Validation(_))));
    assert!(User::query()
        .filter(User::email.eq("tx@example.com"))
        .first()
        .on(db)
        .await?
        .is_none());
    Ok(())
}

const fn rendered(dialect: Dialect) -> Vec<String> {
    let _ = dialect;
    Vec::new()
}

#[test]
fn nothing_to_render_offline() {
    assert!(rendered(Dialect::Sqlite).is_empty());
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await?;
    // The statement Rails sends for `validates_uniqueness_of :email` on create.
    let log = recording(&db);
    let _ = user!("sql@example.com").validate_with().on(&db).await;
    let selects = unique_selects(&log);
    assert_eq!(
        selects.first().map(String::as_str),
        Some(r#"SELECT 1 AS one FROM "v1_users" WHERE "v1_users"."email" = ? LIMIT ?"#),
        "{selects:?}"
    );
    Ok(())
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("v1_validations: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    let log = recording(&db);
    let _ = user!("sql@example.com").validate_with().on(&db).await;
    let selects = unique_selects(&log);
    assert_eq!(
        selects.first().map(String::as_str),
        Some(r#"SELECT 1 AS one FROM "v1_users" WHERE "v1_users"."email" = $1 LIMIT $2"#),
        "{selects:?}"
    );
    raw::execute("DROP TABLE v1_users").run().on(&db).await?;
    Ok(())
}
