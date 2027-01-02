//! Migration runs that say what went wrong: the error names the migration that failed, and the
//! database remembers it, for the rollback and the repair that follow.

use std::{
    future::Future,
    sync::{Arc, Mutex, PoisonError},
};

use loco_orm::{
    migrate::{Direction, Event, Mark, MigrationState, Migrator, Status},
    raw, Db,
};

use crate::{
    app::object::AnyApp,
    errors::Error,
    say::{say, say_args},
    Result,
};

/// The key of `ar_internal_metadata` that holds the last failure ([`Failure::stored`]).
const FAILED_MIGRATION: &str = "failed_migration";

/// A migration failed: which one, what is left of it, and why ([`source`](Self::source)).
#[derive(Debug)]
#[non_exhaustive]
pub struct MigrationFailed {
    /// The migration's version number.
    pub version: i64,
    /// The migration's name (`create_posts`).
    pub name: String,
    /// Whether it was being applied or reverted.
    pub direction: Direction,
    /// Some of what it did is still in the database (it does not run in a transaction).
    /// `false` when all of it was undone.
    pub stopped: bool,
    /// What the run knows about the cause that the error does not say.
    pub hint: Option<String>,
    /// The database's error.
    pub source: Box<loco_orm::Error>,
}

impl std::fmt::Display for MigrationFailed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self {
            version,
            name,
            source,
            ..
        } = self;
        if self.direction == Direction::Down {
            f.write_str("reverting ")?;
        }
        let result = if self.stopped {
            write!(
                f,
                "migration {version} {name} stopped half way: {source}. It does not run in a \
                 transaction, so what it did before that stays. Run `cargo loco db migrations \
                 repair`"
            )
        } else {
            write!(
                f,
                "migration {version} {name} failed, and nothing of it was kept: {source}"
            )
        };
        self.hint
            .as_ref()
            .map_or(result, |hint| result.and_then(|()| write!(f, ". {hint}")))
    }
}

impl std::error::Error for MigrationFailed {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        // `Display` prints the cause, so what comes next in the chain is the cause's own.
        std::error::Error::source(&*self.source)
    }
}

impl MigrationFailed {
    /// The database's user lacks a right; [`hint`](Self::hint) says which to grant.
    #[must_use]
    pub fn is_denied(&self) -> bool {
        is_denied(&self.source)
    }

    /// It waited for a lock and gave up: nothing is wrong with the migration.
    #[must_use]
    pub fn is_blocked(&self) -> bool {
        use loco_orm::error::{Error, TimeoutSource};
        matches!(
            *self.source,
            Error::LockTimeout
                | Error::StatementTimeout {
                    by: TimeoutSource::DatabaseLocked { .. }
                }
        )
    }
}

/// PostgreSQL's `insufficient_privilege`.
pub fn is_denied(err: &loco_orm::Error) -> bool {
    matches!(err, loco_orm::Error::Database(error) if error.code.as_deref() == Some("42501"))
}

/// What to do about `message`, PostgreSQL's refusal of something to `user`.
fn missing_right(message: &str, user: &str, database: &str) -> String {
    let quoted = |name: &str| format!("\"{}\"", name.trim_matches('"').replace('"', "\"\""));
    let to = quoted(user);
    let after = |start: &str| message.strip_prefix(start).map(str::trim);
    let grant = if let Some(schema) = after("permission denied for schema ") {
        format!("GRANT USAGE, CREATE ON SCHEMA {} TO {to}", quoted(schema))
    } else if after("permission denied for database ").is_some() {
        format!("GRANT CREATE ON DATABASE {} TO {to}", quoted(database))
    } else if let Some(table) = after("permission denied for table ") {
        format!("GRANT ALL ON TABLE {} TO {to}", quoted(table))
    } else if let Some(sequence) = after("permission denied for sequence ") {
        format!("GRANT ALL ON SEQUENCE {} TO {to}", quoted(sequence))
    } else if let Some(table) = after("must be owner of table ") {
        format!("ALTER TABLE {} OWNER TO {to}", quoted(table))
    } else {
        // An extension, or a server that speaks another language.
        return format!(
            "The user {to} may not do this in the database {}: grant it the right, or run the \
             migrations as a user who has it",
            quoted(database)
        );
    };
    format!(
        "The user {to} may not do this in the database {}. As its owner or a superuser, connected \
         to that database, run: {grant};",
        quoted(database)
    )
}

/// The queue's tables are not made by a migration, and may be in a database of their own: when
/// its user may not create them, say who that is, where, and what to grant.
pub fn explain_queue_refusal(err: Error, config: &crate::config::Config) -> Error {
    const REFUSED: &str = "permission denied for schema ";
    let text = err.to_string();
    let Some(at) = text.find(REFUSED) else {
        return err;
    };
    let schema = text[at + REFUSED.len()..]
        .split(|c: char| c.is_whitespace() || c == ';')
        .next();
    let uri = super::queue_database(config).unwrap_or(&config.database.uri);
    let user = uri
        .split_once("://")
        .and_then(|(_, rest)| rest.rsplit_once('@'))
        .map_or("", |(login, _)| login.split(':').next().unwrap_or(login));
    if user.is_empty() {
        return err;
    }
    let database = loco_orm::migrate::DbConfig::primary(uri).database();
    let hint = missing_right(
        &format!("{REFUSED}{}", schema.unwrap_or("public")),
        user,
        &database,
    );
    Error::Message(format!(
        "cannot create the tables of the queue: {text}. {hint}"
    ))
}

/// The migration the last run ended with.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Failure {
    version: i64,
    direction: Direction,
    stopped: bool,
}

impl Failure {
    /// `up 20240101000001 undone`, as `ar_internal_metadata` holds it.
    fn stored(&self) -> String {
        format!(
            "{} {} {}",
            match self.direction {
                Direction::Up => "up",
                Direction::Down => "down",
            },
            self.version,
            if self.stopped { "stopped" } else { "undone" }
        )
    }

    fn parse(stored: &str) -> Option<Self> {
        let mut words = stored.split(' ');
        let direction = match words.next()? {
            "up" => Direction::Up,
            "down" => Direction::Down,
            _ => return None,
        };
        Some(Self {
            version: words.next()?.parse().ok()?,
            direction,
            stopped: words.next()? == "stopped",
        })
    }

    /// The failure of the last run on `db`; none when it succeeded, or nothing is known.
    async fn last(db: &Db) -> Result<Option<Self>> {
        let stored = db.internal_metadata().get(db, FAILED_MIGRATION).await?;
        Ok(stored.as_deref().and_then(Self::parse))
    }

    async fn remember(&self, db: &Db) -> loco_orm::Result<()> {
        let metadata = db.internal_metadata();
        metadata.create_table(db).await?;
        metadata.set(db, FAILED_MIGRATION, &self.stored()).await
    }

    async fn forget(db: &Db) -> loco_orm::Result<()> {
        let metadata = db.internal_metadata();
        match metadata.get(db, FAILED_MIGRATION).await? {
            Some(stored) if !stored.is_empty() => metadata.set(db, FAILED_MIGRATION, "").await,
            _ => Ok(()),
        }
    }
}

/// A migrator whose failures come back as [`MigrationFailed`] and are remembered.
pub struct Runs<'a> {
    db: &'a Db,
    pub migrator: Migrator<'a>,
    failed: Arc<Mutex<Option<(Failure, String)>>>,
}

impl<'a> Runs<'a> {
    pub fn new(db: &'a Db, migrator: Migrator<'a>) -> Self {
        let failed = Arc::new(Mutex::new(None));
        let slot = Arc::clone(&failed);
        let migrator = migrator.on_event(move |event| {
            if let Event::MigrationFailed {
                version,
                name,
                direction,
                stopped,
            } = event
            {
                let failure = Failure {
                    version: *version,
                    direction: *direction,
                    stopped: *stopped,
                };
                *slot.lock().unwrap_or_else(PoisonError::into_inner) =
                    Some((failure, name.clone()));
            }
        });
        Self {
            db,
            migrator,
            failed,
        }
    }

    /// A table or a type is already there, and no migration is recorded: another tool, or Loco
    /// 1.x, built this database.
    async fn hint(&self, failure: &Failure, source: &loco_orm::Error) -> Option<String> {
        let loco_orm::Error::Database(error) = source else {
            return None;
        };
        if is_denied(source) {
            return Some(self.missing_right(&error.message).await);
        }
        // 42P07: duplicate_table, 42710: duplicate_object. SQLite has one code for every
        // mistake in a statement.
        let exists = matches!(error.code.as_deref(), Some("42P07" | "42710"))
            || (self.db.dialect() == loco_orm::Dialect::Sqlite
                && error.message.ends_with("already exists"));
        if !exists || failure.direction != Direction::Up || failure.stopped {
            return None;
        }
        let status = self.migrator.status().await.ok()?;
        status
            .iter()
            .all(|s| s.state == MigrationState::Pending)
            .then(|| {
                let ledger = self.migrator.ledger_table_name();
                format!(
                    "`{ledger}` records no migration, but this database is not empty. If \
                     Loco 1.x migrated it, restore its `seaql_migrations` table and run `cargo \
                     loco db migrations import`. If migrations of 2.0 built it, restore the rows \
                     of `{ledger}`"
                )
            })
    }

    /// The database refused `message` to the app's user: who that is, where, and what to grant.
    async fn missing_right(&self, message: &str) -> String {
        let names =
            raw::query::<(String, String)>("SELECT current_user::text, current_database()::text")
                .first()
                .on(self.db)
                .await;
        let (user, database) = names.ok().flatten().unzip();
        missing_right(
            message,
            user.as_deref().unwrap_or("app"),
            database.as_deref().unwrap_or_default(),
        )
    }

    /// The user may not even create the table that records the migrations, so none has started:
    /// name the one that would have.
    async fn before_the_first(&self, source: &loco_orm::Error) -> Option<MigrationFailed> {
        let loco_orm::Error::Database(error) = source else {
            return None;
        };
        if !is_denied(source) {
            return None;
        }
        let status = self.migrator.status().await.ok()?;
        let next = status.iter().find(|s| s.state == MigrationState::Pending)?;
        Some(MigrationFailed {
            version: next.version,
            name: next.name.clone(),
            direction: Direction::Up,
            stopped: false,
            hint: Some(self.missing_right(&error.message).await),
            source: Box::new(source.clone()),
        })
    }

    /// Wait for `run`, a call on [`migrator`](Self::migrator).
    pub async fn finish<T>(&self, run: impl Future<Output = loco_orm::Result<T>>) -> Result<T> {
        let result = run.await;
        let failed = self
            .failed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        // What is remembered only improves a later message: a role that may not write it still
        // gets this one.
        let (result, noted) = match (result, failed) {
            (Ok(value), _) => (Ok(value), Failure::forget(self.db).await),
            (Err(source), Some((failure, name))) => {
                let lost = matches!(source, loco_orm::Error::ConnectionLost { .. });
                let noted = if lost {
                    Ok(())
                } else {
                    failure.remember(self.db).await
                };
                let hint = if lost {
                    None
                } else {
                    self.hint(&failure, &source).await
                };
                let error = MigrationFailed {
                    version: failure.version,
                    name,
                    direction: failure.direction,
                    stopped: failure.stopped,
                    hint,
                    source: Box::new(source),
                };
                (Err(Error::Any(Box::new(error))), noted)
            }
            (Err(source), None) => {
                let failed = self.before_the_first(&source).await;
                let error =
                    failed.map_or_else(|| source.into(), |failed| Error::Any(Box::new(failed)));
                (Err(error), Ok(()))
            }
        };
        if let Err(err) = noted {
            tracing::debug!(error = %err, "did not note how the migration ended");
        }
        result
    }
}

/// `cargo loco db rollback [steps]`: one step without a number.
///
/// Right after a migration failed and was undone, no number is refused: the last applied
/// migration is then the one before it, which is hardly the one meant.
pub async fn rollback(hooks: AnyApp, db: &Db, steps: Option<u32>) -> Result<()> {
    rollback_with(super::cli_runs(hooks, db), steps, |line| {
        say_args(format_args!("{line}"));
    })
    .await
}

pub(super) async fn rollback_with(
    runs: Runs<'_>,
    steps: Option<u32>,
    report: impl Fn(&str),
) -> Result<()> {
    if steps.is_none() {
        refuse_after_failure(&runs).await?;
    }
    let asked = steps.unwrap_or(1);
    if asked == 0 {
        report("Rolled back nothing: 0 migrations were asked for");
        return Ok(());
    }
    let reverted = runs.finish(runs.migrator.down(asked)).await?.len();
    if reverted == 0 {
        report("Nothing to roll back: no migration is applied");
    } else if reverted < asked as usize {
        report(&format!(
            "Rolled back {reverted} of the {asked} migrations asked for: no more are applied"
        ));
    }
    Ok(())
}

async fn refuse_after_failure(runs: &Runs<'_>) -> Result<()> {
    let Some(failure) = Failure::last(runs.db).await? else {
        return Ok(());
    };
    if failure.direction != Direction::Up || failure.stopped {
        return Ok(());
    }
    let status = runs.migrator.status().await?;
    let Some(failed) = status
        .iter()
        .find(|s| s.version == failure.version && s.state == MigrationState::Pending)
    else {
        return Ok(());
    };
    let Some(last) = status
        .iter()
        .rev()
        .find(|s| matches!(s.state, MigrationState::Applied | MigrationState::Missing))
    else {
        return Ok(());
    };
    Err(Error::coded(
        "migration_undone",
        format!(
            "migration {} {} failed and was undone when it did: there is nothing of it to roll back",
            failed.version, failed.name
        ),
        format!(
            "correct it and run `cargo loco db migrate`. To roll back the migration before it, {} \
             {}, run `cargo loco db rollback 1`",
            last.version, last.name
        ),
    ))
}

/// `cargo loco db status`: the table, then what is wrong with it.
///
/// # Errors
///
/// When a migration stopped half way: nothing runs until it is repaired.
pub async fn show_status(hooks: AnyApp, db: &Db) -> Result<()> {
    let migrator = super::migrator_of(hooks, db);
    let status = migrator.status().await?;
    say!("{}", Status::table(&status));
    for line in missing_lines(&status) {
        say!("{line}");
    }
    for reused in status.iter().filter_map(|s| s.reused.as_ref()) {
        say!("warning: {reused}");
    }
    super::say_unconverted_values(&migrator).await?;
    if status.iter().any(|s| s.state == MigrationState::Dirty) {
        super::refuse_dirty(hooks, db).await?;
    }
    Ok(())
}

/// A warning for each migration the code does not have. Not an error: while a new version of
/// the app is rolled out, the old one sees them.
fn missing_lines(status: &[Status]) -> Vec<String> {
    status
        .iter()
        .filter(|s| s.state == MigrationState::Missing && s.version != 0)
        .map(|s| super::unknown_line(s.version, &s.name))
        .collect()
}

/// `cargo loco db migrations repair [--applied | --reverted]`: clear the migration that stopped
/// half way.
///
/// # Errors
///
/// Without a `mark`, when something the migration did may be in the database: only a person can
/// say whether to undo or to finish it.
pub async fn repair(hooks: AnyApp, db: &Db, mark: Option<Mark>) -> Result<()> {
    repair_with(super::cli_runs(hooks, db), mark, |line| {
        say_args(format_args!("{line}"));
    })
    .await
}

pub(super) async fn repair_with(
    runs: Runs<'_>,
    mark: Option<Mark>,
    report: impl Fn(&str),
) -> Result<()> {
    let migrator = &runs.migrator;
    let last = Failure::last(runs.db).await?.filter(|f| f.stopped);
    let direction = last.as_ref().map_or(Direction::Up, |f| f.direction);
    let Some(stopped) = migrator.stopped(direction).await? else {
        return settle_reused(&runs, mark, report).await;
    };
    let what = format!("migration {} {}", stopped.version, stopped.name);
    migrator.drop_invalid_indexes(&stopped).await?;
    for index in &stopped.invalid_indexes {
        report(&format!(
            "Dropped the invalid index '{index}' that {what} left"
        ));
    }

    // Without a record of the failure, the process was killed: the operation it was in can
    // have ended.
    let known = last.is_some_and(|f| f.version == stopped.version);
    let mark = match mark {
        Some(mark) => mark,
        None if known && stopped.nothing_ran && direction == Direction::Up => Mark::Reverted,
        None if known && stopped.nothing_ran => Mark::Applied,
        None => return Err(undecided(&what, direction, &stopped)),
    };
    runs.finish(migrator.repair(stopped.version, mark)).await?;
    report(&match mark {
        Mark::Applied => format!("Recorded {what} as applied"),
        Mark::Reverted => {
            format!("Recorded {what} as not applied: `cargo loco db migrate` runs it")
        }
    });
    Ok(())
}

/// What `repair` does when no migration stopped half way: say which of two migrations with one
/// version ran.
async fn settle_reused(runs: &Runs<'_>, mark: Option<Mark>, report: impl Fn(&str)) -> Result<()> {
    let status = runs.migrator.status().await?;
    let reused: Vec<_> = status.into_iter().filter_map(|s| s.reused).collect();
    let Some(first) = reused.first() else {
        report("Nothing to repair: no migration is recorded as stopped half way");
        return Ok(());
    };
    let Some(Mark::Applied) = mark else {
        return Err(Error::Message(first.to_string()));
    };
    for found in &reused {
        runs.migrator.repair(found.version, Mark::Applied).await?;
        report(&format!(
            "Recorded migration {} {} as applied; it was recorded as {}",
            found.version, found.name, found.applied
        ));
    }
    Ok(())
}

fn undecided(
    what: &str,
    direction: Direction,
    stopped: &loco_orm::migrate::StoppedMigration,
) -> Error {
    let list = |operations: &[String]| {
        if operations.is_empty() {
            "none".to_string()
        } else {
            operations.join(", ")
        }
    };
    let (back, forth) = match direction {
        Direction::Up => ("--reverted", "--applied"),
        Direction::Down => ("--applied", "--reverted"),
    };
    Error::coded(
        "migration_dirty",
        format!(
            "{what} stopped half way{}. Operations that ran: {}. Operations that did not, or not to \
             their end: {}",
            if direction == Direction::Down {
                " while it was reverted"
            } else {
                ""
            },
            list(&stopped.completed),
            list(&stopped.remaining),
        ),
        format!(
            "look at the database, then either undo what is there and run `cargo loco db migrations \
             repair {back}`, or do the rest by hand and run `cargo loco db migrations repair {forth}`"
        ),
    )
}
