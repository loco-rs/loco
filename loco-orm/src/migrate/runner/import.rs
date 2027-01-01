//! Carrying over the migrations `SeaORM` recorded in `seaql_migrations`, and refusing to run
//! on a database whose records were not carried over. On `SQLite`, also finding the values Loco 1.x
//! wrote in another form than this version compares and reads.

use std::collections::BTreeMap;

use loco_orm_macros::boxed;

use super::super::InternalMetadata;
use super::{ledger_ddl, Entry, Migrator, Recorded, Session};
use crate::error::{Dialect, Error, Result};
use crate::render::ddl::quote;
use crate::types::{Bind, NaiveDateTime, Timestamp};

/// The table `SeaORM` records applied migrations in.
const LOCO_1_LEDGER: &str = "seaql_migrations";

/// The internal metadata key for the names `seaql_migrations` had at the last import, one to a line.
const IMPORTED: &str = "imported_migrations";

/// What a `SQLite` column declared as `ty` holds, when Loco 1.x wrote it in another form.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OldForm {
    Datetime,
    Time,
    Uuid,
}

impl OldForm {
    /// By declared type: `timestamp_with_timezone_text`, `datetime_text`, `time_text` and
    /// `uuid_text` are what 1.x declared; a table rebuilt since has the types of this version.
    fn of(ty: &str) -> Option<Self> {
        let ty = ty.to_ascii_lowercase();
        if ty.contains("timestamp") || ty.contains("datetime") {
            Some(Self::Datetime)
        } else if ty.starts_with("time") {
            Some(Self::Time)
        } else if ty.contains("uuid") {
            Some(Self::Uuid)
        } else {
            None
        }
    }

    /// The condition that holds for a value of the old form, with `c` the quoted column. A value
    /// that is neither form is not matched: converting would leave it alone too.
    fn condition(self, c: &str) -> String {
        match self {
            Self::Datetime => format!(
                "typeof({c}) = 'text' AND {c} GLOB '????-??-??[T ]??:??:??*' \
                 AND strftime('%s', substr({c}, 1, 19) || ltrim(substr({c}, 20), '.0123456789')) IS NOT NULL \
                 AND NOT (substr({c}, 11, 1) = ' ' AND (length({c}) = 19 OR (length({c}) = 26 \
                 AND substr({c}, 20) GLOB '.[0-9][0-9][0-9][0-9][0-9][0-9]' AND substr({c}, 20) <> '.000000')))"
            ),
            Self::Time => format!("typeof({c}) = 'text' AND {c} GLOB '??:??:??*'"),
            Self::Uuid => format!("typeof({c}) = 'blob' AND length({c}) = 16"),
        }
    }
}

/// One row of `seaql_migrations` and the migration in the code it stands for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportedMigration {
    /// The name `SeaORM` recorded (`m20220101_000001_users`).
    pub source: String,
    /// The version of the migration in the code.
    pub version: i64,
    /// The name of the migration in the code (`users`).
    pub name: String,
    /// When `SeaORM` applied it.
    pub applied_at: Timestamp,
}

/// What [`Migrator::import_plan`] found and [`Migrator::import`] did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MigrationImport {
    /// Migrations to record as applied (recorded, once `import` returned).
    pub imported: Vec<ImportedMigration>,
    /// Migrations `schema_migrations` already records.
    pub recorded: Vec<ImportedMigration>,
    /// Names in `seaql_migrations` that no migration in the code has. While there is one,
    /// nothing is imported.
    pub unmatched: Vec<String>,
    /// Version and name of the migrations in the code that neither table records: the next
    /// `up` runs them.
    pub pending: Vec<(i64, String)>,
}

/// The plan as `cargo loco db migrations import` prints it, one line per migration.
impl std::fmt::Display for MigrationImport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.imported.is_empty() && self.recorded.is_empty() && self.unmatched.is_empty() {
            return f.write_str("seaql_migrations records no migrations: nothing to import");
        }
        let mut lines = Vec::new();
        for m in &self.imported {
            lines.push(format!(
                "    import  {}  ->  {} {}",
                m.source, m.version, m.name
            ));
        }
        for m in &self.recorded {
            lines.push(format!("  recorded  {}", m.source));
        }
        for name in &self.unmatched {
            lines.push(format!(
                " unmatched  {name}  (no migration with this version and name in the app)"
            ));
        }
        for (version, name) in &self.pending {
            lines.push(format!(
                "   pending  {version} {name}  (`db migrate` runs it)"
            ));
        }
        f.write_str(&lines.join("\n"))
    }
}

/// A row of `seaql_migrations`.
struct Source {
    name: String,
    applied_at: Option<i64>,
}

/// `m20220101_000001_users` → `(20220101000001, "users")`, as `migrations!` reads a module
/// name; `None` for a name of another form.
fn parse_name(text: &str) -> Option<(i64, String)> {
    let rest = text.strip_prefix('m')?;
    let mut digits = String::new();
    let mut name = Vec::new();
    for part in rest.split('_') {
        if name.is_empty() && !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()) {
            digits.push_str(part);
        } else {
            name.push(part);
        }
    }
    let name = name.join("_");
    if name.is_empty() {
        return None;
    }
    Some((digits.parse().ok()?, name))
}

/// The migration in the code that `source` recorded.
///
/// Version and name have to agree. A name alone is enough in two cases, when one migration has
/// it: `SeaORM` recorded a name without a version, or several migrations under one version, which
/// loco-orm does not accept, so all but one had to be given a new version.
fn matching<'e>(source: &str, sources: &[Source], entries: &[&'e Entry]) -> Option<&'e Entry> {
    let parsed = parse_name(source);
    if let Some((version, name)) = &parsed {
        if let Some(entry) = entries
            .iter()
            .find(|e| e.version == *version && e.name == *name)
        {
            return Some(entry);
        }
        let shared = sources
            .iter()
            .filter(|s| parse_name(&s.name).is_some_and(|(v, _)| v == *version))
            .count()
            > 1;
        if !shared {
            return None;
        }
    }
    let name = parsed.map_or_else(|| source.to_owned(), |(_, name)| name);
    let mut named = entries.iter().filter(|e| e.name == name);
    let entry = named.next()?;
    named.next().is_none().then_some(*entry)
}

/// Sort the rows of `seaql_migrations` into a plan. `now` stands in for a missing time.
fn plan(
    sources: &[Source],
    entries: &[&Entry],
    rows: &BTreeMap<i64, Recorded>,
    now: Timestamp,
) -> MigrationImport {
    let mut out = MigrationImport::default();
    let mut seen = Vec::new();
    for source in sources {
        let entry = matching(&source.name, sources, entries).filter(|e| !seen.contains(&e.version));
        let Some(entry) = entry else {
            out.unmatched.push(source.name.clone());
            continue;
        };
        seen.push(entry.version);
        let migration = ImportedMigration {
            source: source.name.clone(),
            version: entry.version,
            name: entry.name.clone(),
            applied_at: source
                .applied_at
                .and_then(|secs| Timestamp::from_timestamp(secs, 0))
                .unwrap_or(now),
        };
        if rows.contains_key(&entry.version) {
            out.recorded.push(migration);
        } else {
            out.imported.push(migration);
        }
    }
    out.pending = entries
        .iter()
        .filter(|e| !seen.contains(&e.version) && !rows.contains_key(&e.version))
        .map(|e| (e.version, e.name.clone()))
        .collect();
    out
}

impl Session {
    /// Whether an unqualified `table` names a table of this database.
    async fn has_table(&self, table: &str) -> Result<bool> {
        let (sql, name) = match self.dialect {
            Dialect::Postgres => (
                "SELECT 1::bigint WHERE to_regclass($1) IS NOT NULL",
                quote(table),
            ),
            Dialect::Sqlite => (
                "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?",
                table.to_owned(),
            ),
        };
        Ok(!self.fetch(sql, vec![Bind::Text(name)]).await?.is_empty())
    }

    /// Whether the ledger table is where it would be created: on PostgreSQL the first schema of
    /// the search path, not one after it (a schema per tenant has a ledger each).
    #[boxed]
    pub(super) async fn has_ledger(&self) -> Result<bool> {
        if self.dialect == Dialect::Sqlite {
            return self.has_table(&self.table).await;
        }
        let rows = self
            .fetch(
                "SELECT 1::bigint \
                 WHERE to_regclass(quote_ident(current_schema()) || '.' || $1) IS NOT NULL",
                vec![Bind::Text(quote(&self.table))],
            )
            .await?;
        Ok(!rows.is_empty())
    }

    /// Whether Loco 1.x ever migrated this database.
    async fn has_old_ledger(&self) -> Result<bool> {
        use std::sync::atomic::Ordering::Relaxed;
        let known = self.no_old_ledger.as_ref();
        if known.is_some_and(|none| none.load(Relaxed)) {
            return Ok(false);
        }
        let there = self.has_table(LOCO_1_LEDGER).await?;
        if let Some(none) = known {
            none.store(!there, Relaxed);
        }
        Ok(there)
    }

    /// The rows of `seaql_migrations`, by name; none when there is no such table.
    async fn seaorm_rows(&self) -> Result<Vec<Source>> {
        if !self.has_old_ledger().await? {
            return Ok(Vec::new());
        }
        let rows = self
            .fetch(
                format!(
                    "SELECT version, applied_at FROM {} ORDER BY version",
                    quote(LOCO_1_LEDGER)
                ),
                Vec::new(),
            )
            .await?;
        rows.iter()
            .map(|row| {
                Ok(Source {
                    name: row.get_string(0)?.unwrap_or_default(),
                    applied_at: row.get_i64(1)?,
                })
            })
            .collect()
    }

    /// The ledger's rows; none when the ledger does not exist yet.
    #[boxed]
    pub(super) async fn rows_if_any(&self) -> Result<BTreeMap<i64, Recorded>> {
        if self.has_ledger().await? {
            self.rows().await
        } else {
            Ok(BTreeMap::new())
        }
    }

    /// The columns, as `table.column`, that hold a value of an [`OldForm`]. One read per table.
    async fn old_values(&self) -> Result<Vec<String>> {
        if self.dialect != Dialect::Sqlite || !self.has_old_ledger().await? {
            return Ok(Vec::new());
        }
        let columns = self
            .fetch(
                "SELECT t.name, c.name, c.type FROM sqlite_master t, pragma_table_info(t.name) c \
                 WHERE t.type = 'table' AND t.name NOT LIKE 'sqlite\\_%' ESCAPE '\\' \
                 AND t.name NOT IN (SELECT name FROM pragma_table_list \
                     WHERE schema = 'main' AND type = 'shadow') \
                 ORDER BY t.name, c.cid",
                Vec::new(),
            )
            .await?;
        let mut tables: BTreeMap<String, Vec<(String, OldForm)>> = BTreeMap::new();
        for row in &columns {
            let (table, column) = (row.get_string(0)?, row.get_string(1)?);
            let form = OldForm::of(&row.get_string(2)?.unwrap_or_default());
            if let (Some(table), Some(column), Some(form)) = (table, column, form)
                && table != self.table
            {
                tables.entry(table).or_default().push((column, form));
            }
        }
        let mut found = Vec::new();
        for (table, columns) in tables {
            let any: Vec<String> = columns
                .iter()
                .map(|(column, form)| {
                    format!("coalesce(max({}), 0)", form.condition(&quote(column)))
                })
                .collect();
            let sql = format!("SELECT {} FROM {}", any.join(", "), quote(&table));
            for row in &self.fetch(sql, Vec::new()).await? {
                for (i, (column, _)) in columns.iter().enumerate() {
                    if row.get_i64(i)? == Some(1) {
                        found.push(format!("{table}.{column}"));
                    }
                }
            }
        }
        Ok(found)
    }

    /// `Error::UnimportedMigrations` when `SeaORM` migrated this database and the ledger records
    /// none of what it applied, or not what it applied since the import (the app went back to Loco
    /// 1.x for a while). One that was imported and rolled back is no reason. Only reads.
    #[boxed]
    pub(super) async fn refuse_unimported(&self, metadata: &InternalMetadata) -> Result<()> {
        let sources = self.seaorm_rows().await?;
        if sources.is_empty() {
            return Ok(());
        }
        let rows = self.rows_if_any().await?;
        let count = sources.len();
        let mut missing: Vec<String> = sources
            .into_iter()
            .map(|source| source.name)
            .filter(|source| match parse_name(source) {
                Some((version, _)) if rows.contains_key(&version) => false,
                Some((_, name)) => rows.values().all(|r| r.name != name),
                None => rows.values().all(|r| r.name != *source),
            })
            .collect();
        if missing.len() < count {
            let Some(imported) = metadata.get(&self.conn, IMPORTED).await? else {
                return Ok(());
            };
            missing.retain(|name| !imported.lines().any(|line| line == name));
        }
        if missing.is_empty() {
            return Ok(());
        }
        Err(Error::UnimportedMigrations {
            ledger: self.table.clone(),
            count,
            missing,
        })
    }
}

impl Migrator<'_> {
    /// Fail with `Error::UnimportedMigrations` when `SeaORM` migrated this database (Loco 1.x) and
    /// `schema_migrations` records none of what it applied, or not what it applied since the last
    /// [`import`](Self::import). Every other method that opens the
    /// database checks this first, before it changes anything; this one changes nothing at all.
    #[boxed]
    pub async fn check_imported(&self) -> Result<()> {
        Self::finish(self.reader().await?, async |s| {
            s.refuse_unimported(&self.metadata).await
        })
        .await
    }

    /// The `SQLite` columns, as `table.column`, that still hold dates, times or UUIDs in the form
    /// Loco 1.x wrote. Such a value cannot be read, or compares and sorts wrongly without an
    /// error. Changes nothing.
    ///
    /// Looks at columns declared with a date, time or UUID type, so not at one declared `TEXT`.
    /// Always empty on `PostgreSQL`, and on a database without a `seaql_migrations` table.
    #[boxed]
    pub async fn unconverted_columns(&self) -> Result<Vec<String>> {
        Self::finish(self.reader().await?, async |s| s.old_values().await).await
    }

    /// What [`import`](Self::import) would do. Changes nothing.
    #[boxed]
    pub async fn import_plan(&self) -> Result<MigrationImport> {
        let entries = self.entries()?;
        self.with_unchecked_session(async |s| self.plan_in(s, &entries).await)
            .await
    }

    /// Record the migrations `SeaORM` applied (`seaql_migrations`) in `schema_migrations`, in one
    /// transaction, with the time `SeaORM` applied each, and the environment in
    /// `ar_internal_metadata` when none is stored. No other table is written, and
    /// `seaql_migrations` stays. A migration already recorded is left as it is, so running it
    /// again changes nothing.
    ///
    /// # Errors
    /// `Error::UnmatchedMigrations` when `seaql_migrations` names a migration that is not in the
    /// code; nothing is changed then.
    #[boxed]
    pub async fn import(&self) -> Result<MigrationImport> {
        let entries = self.entries()?;
        self.with_unchecked_session(async |s| {
            s.begin().await?;
            let done = async {
                let import = self.import_in(s, &entries).await?;
                s.execute("COMMIT").await?;
                Ok(import)
            }
            .await;
            if done.is_err() {
                s.rollback().await;
            }
            done
        })
        .await
    }

    async fn plan_in(&self, s: &Session, entries: &[&Entry]) -> Result<MigrationImport> {
        let sources = s.seaorm_rows().await?;
        let rows = s.rows_if_any().await?;
        Ok(plan(&sources, entries, &rows, self.db.now()))
    }

    async fn import_in(&self, s: &Session, entries: &[&Entry]) -> Result<MigrationImport> {
        let import = self.plan_in(s, entries).await?;
        if !import.unmatched.is_empty() {
            return Err(Error::UnmatchedMigrations {
                names: import.unmatched,
            });
        }
        let names: Vec<&str> = import
            .imported
            .iter()
            .chain(&import.recorded)
            .map(|m| m.source.as_str())
            .collect();
        if !names.is_empty() {
            let names = names.join("\n");
            if self.metadata.get(&s.conn, IMPORTED).await?.as_ref() != Some(&names) {
                self.metadata.create_table(&s.conn).await?;
                self.metadata.set(&s.conn, IMPORTED, &names).await?;
            }
            // Without a mark, a test run would take the database for one it may empty.
            if let Some(environment) = &self.environment
                && self.metadata.get(&s.conn, "environment").await?.is_none()
            {
                self.metadata
                    .record_environment(&s.conn, environment, &[])
                    .await?;
            }
        }
        if import.imported.is_empty() {
            return Ok(import);
        }
        s.execute(ledger_ddl(&self.ledger, s.dialect)).await?;
        for migration in &import.imported {
            let applied_at: NaiveDateTime = migration.applied_at.naive_utc();
            if let Some(entry) = entries.iter().find(|e| e.version == migration.version) {
                s.insert_row(entry, applied_at, false).await?;
            }
        }
        Ok(import)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::migrate::{Change, Migrations};

    struct Noop;
    impl Change for Noop {}

    fn sources(names: &[&str]) -> Vec<Source> {
        names
            .iter()
            .map(|name| Source {
                name: (*name).to_owned(),
                applied_at: Some(1_700_000_000),
            })
            .collect()
    }

    /// `(imported versions, unmatched names)` of importing `old` into an app with `code`.
    fn planned(old: &[&str], code: &[(i64, &str)]) -> (Vec<i64>, Vec<String>) {
        let migrations = code.iter().fold(Migrations::new(), |all, (version, name)| {
            all.add(*version, name, Noop)
        });
        let entries = migrations.sorted().unwrap();
        let now = Timestamp::from_timestamp(0, 0).unwrap();
        let plan = plan(&sources(old), &entries, &BTreeMap::new(), now);
        (
            plan.imported.iter().map(|m| m.version).collect(),
            plan.unmatched,
        )
    }

    #[test]
    fn names_are_read_as_the_migrations_macro_reads_them() {
        assert_eq!(
            parse_name("m20220101_000001_users"),
            Some((20_220_101_000_001, "users".to_owned()))
        );
        assert_eq!(
            parse_name("m20220101_000001_add_2fa_to_users"),
            Some((20_220_101_000_001, "add_2fa_to_users".to_owned()))
        );
        assert_eq!(parse_name("create_users"), None);
        assert_eq!(parse_name("m20220101_000001"), None);
    }

    #[test]
    fn version_and_name_have_to_agree() {
        assert_eq!(
            planned(&["m1_users", "m2_posts"], &[(1, "users"), (2, "articles")]),
            (vec![1], vec!["m2_posts".to_owned()])
        );
        // Another migration of the same name does not stand in for a missing one.
        assert_eq!(
            planned(&["m1_add_index"], &[(7, "add_index")]),
            (vec![], vec!["m1_add_index".to_owned()])
        );
    }

    #[test]
    fn a_version_used_twice_or_missing_matches_by_name() {
        assert_eq!(
            planned(&["m1_posts", "m1_users"], &[(1, "users"), (2, "posts")]),
            (vec![2, 1], vec![])
        );
        assert_eq!(planned(&["users"], &[(1, "users")]), (vec![1], vec![]));
        assert_eq!(
            planned(&["users"], &[(1, "users"), (2, "users")]),
            (vec![], vec!["users".to_owned()])
        );
    }
}
