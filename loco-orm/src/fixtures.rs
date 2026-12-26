//! Fixtures: named rows loaded from YAML, one file per table, with Rails' rules.
//!
//! ```yaml
//! # authors.yml
//! DEFAULTS: &DEFAULTS
//!   active: true
//! david:
//!   <<: *DEFAULTS
//!   name: David
//! mary:
//!   <<: *DEFAULTS
//!   name: Mary
//!   active: false
//!
//! # posts.yml
//! welcome:
//!   title: Welcome from $LABEL
//!   author: david        # the belongs_to's name; written as `author_id`
//! ```
//!
//! ```
//! # use loco_orm::prelude::*; use loco_orm::fixtures::Fixtures; #[model] #[has_many(posts: Post)] pub struct Author { id: Id<Author> }
//! # #[model] #[belongs_to(author: Author)] pub struct Post { id: Id<Post>, author_id: Id<Author> } fn main() {} async fn run(db: Db) -> Result<()> {
//! let fx = Fixtures::new()
//!     .table_file::<Author>("fixtures/authors.yml")?
//!     .table_file::<Post>("fixtures/posts.yml")?
//!     .refer(Post::author);
//! let tx = db.begin().await?;           // rolled back when dropped: the test's rollback
//! fx.load().on(&tx).await?;
//! let david: Author = fx.get("david").on(&tx).await?;
//! # Ok(()) }
//! ```
//!
//! What it does, as `ActiveRecord::FixtureSet` does:
//!
//! * a row's id is [`identify`] of its label (`crc32(label) % (2^30 - 1)`) when the YAML gives
//!   none, so two fixture files can name each other without knowing a number;
//! * `refer(Post::author)` makes the key `author` a *label reference*: its value is a label and
//!   the loader writes `author_id = identify(label)`;
//! * `DEFAULTS` is ignored as a row (a YAML anchor: rows merge it with `<<: *DEFAULTS`, as in Rails); `$LABEL` in a string is the row's label. ERB is
//!   replaced by [`Fixtures::with_template`] (`<%= expression %>` tags answered by a Rust
//!   closure); any other `<% %>` is an error, not text;
//! * a column the row leaves out takes the database's `DEFAULT`; `!binary` values are base64;
//!   `_fixture: { ignore: [..] }` drops YAML-anchor-only labels;
//! * `created_at` / `updated_at` (every managed timestamp column) default to the load's clock;
//! * every value is read as its column's type, so a bad one is an error naming the table, label
//!   and column, before anything is written. A key that is no column is an error too.
//!
//! The loader writes with plain `INSERT`s through the connection it is given. Pass a
//! [`Transaction`](crate::Transaction) and dropping it rolls the fixtures back, which is how a
//! test starts from a clean database each time.
mod folder;
pub use folder::FixtureFolder;

use std::collections::BTreeMap;
use std::fmt::Write as _;

use loco_orm_macros::boxed;
use serde_yaml::Value as Yaml;

use crate::ast::Statement;
use crate::error::{Error, Result};
use crate::exec::{atomically, Dialect, Erased, Executor, Primary};
use crate::load::{foreign_key_columns, Relation};
use crate::model::{ColumnInfo, Keyed, Model, Morph};
use crate::render::quote::{ident, ident_list, text};
use crate::types::{Bind, DbBoolEnum, DbIntEnum, Element, Id, LogicalType, SqlType, Timestamp};

/// Encrypts one fixture value into the bind the column stores.
type EncryptFn = fn(&str) -> Bind;

/// What a name of an `enum` stands for in the column (`{ unread: 0, forgotten: nil, enabled: true }`).
#[derive(Clone, Copy, Debug)]
enum EnumStored {
    Int(i32),
    Null,
    Bool(bool),
}

/// Rails' `ActiveRecord::FixtureSet::MAX_ID`.
const MAX_ID: u32 = (1 << 30) - 1;

/// The id Rails gives a fixture with this label: `Zlib.crc32(label) % (2^30 - 1)`.
#[must_use]
pub fn identify(label: &str) -> i64 {
    i64::from(crc32(label.as_bytes()) % MAX_ID)
}

/// The fixture set names `fixtures :all` loads (Rails `test_fixtures.rb`): every `*.yml` under
/// each of `paths`, at any depth, named by its path below that directory without `.yml`
/// (`namespaced/accounts`), sorted and without repeats. A file under `file_fixture_path` is
/// left out (it holds a test's data files, not fixtures). `owner` names the test class in the
/// error for no paths.
///
/// # Errors
/// `Error::Configuration` with Rails' message ("No fixture path found. Please set
/// `<owner>.fixture_paths`.") when `paths` is empty.
pub fn all_table_names(
    owner: &str,
    paths: &[std::path::PathBuf],
    file_fixture_path: Option<&std::path::Path>,
) -> Result<Vec<String>> {
    if paths.is_empty() {
        return Err(Error::Configuration(format!(
            "No fixture path found. Please set `{owner}.fixture_paths`."
        )));
    }
    let mut names = Vec::new();
    for dir in paths {
        let mut files = Vec::new();
        collect_yml(dir, &mut files).map_err(|e| {
            Error::Configuration(format!("fixtures: cannot read {}: {e}", dir.display()))
        })?;
        for file in files {
            if file_fixture_path.is_some_and(|skip| file.starts_with(skip)) {
                continue;
            }
            if let Ok(rest) = file.strip_prefix(dir) {
                let name = rest.with_extension("").to_string_lossy().replace('\\', "/");
                names.push(name);
            }
        }
    }
    names.sort();
    names.dedup();
    Ok(names)
}

/// Moves the sequence behind `column` past the largest id of `table` (Rails' `reset_pk_sequence!`).
fn reset_sequence_sql(table: &str, column: &str) -> String {
    let sequence = format!(
        "pg_get_serial_sequence({}, {})",
        text(&ident(table)),
        text(column)
    );
    let (table, column) = (ident(table), ident(column));
    format!(
        "SELECT setval({sequence}, \
         (SELECT COALESCE(MAX({column}), 1) FROM {table}), \
         (SELECT COUNT(*) > 0 FROM {table})) \
         WHERE {sequence} IS NOT NULL"
    )
}

/// The `created_at` / `updated_at` / `created_on` / `updated_on` columns a join table has.
async fn join_timestamp_columns(db: Erased<'_>, table: &str) -> Result<Vec<String>> {
    let sql = match db.dialect() {
        Dialect::Postgres => format!(
            "SELECT column_name::text FROM information_schema.columns \
             WHERE table_schema = current_schema() AND table_name = {}",
            text(table)
        ),
        _ => format!("SELECT name FROM pragma_table_info({})", text(table)),
    };
    let mut found = Vec::new();
    for row in &db.__fetch(plain(&sql)).await? {
        if let Some(name) = row.get_string(0)?
            && matches!(
                name.as_str(),
                "created_at" | "updated_at" | "created_on" | "updated_on"
            )
        {
            found.push(name);
        }
    }
    Ok(found)
}

/// One part of a composite key, `None` when `text` is no value of the column's type.
fn key_part(kind: LogicalType, text: &str) -> Option<Bind> {
    Some(match kind {
        LogicalType::SmallInt => Bind::I16(text.parse().ok()?),
        LogicalType::Integer => Bind::I32(text.parse().ok()?),
        LogicalType::BigInt => Bind::I64(text.parse().ok()?),
        LogicalType::Uuid => Bind::Uuid(text.parse().ok()?),
        LogicalType::Text => Bind::Text(text.to_owned()),
        _ => return None,
    })
}

/// The ids Rails gives a fixture with a composite primary key of `width` columns:
/// `(identify(label) << i) % MAX_ID` for the i-th key column (`ActiveRecord::FixtureSet.composite_identify`).
#[must_use]
pub fn composite_identify(label: &str, width: usize) -> Vec<i64> {
    let base = identify(label);
    (0..width)
        .map(|i| (base << i) % i64::from(MAX_ID))
        .collect()
}

/// The uuid Rails gives a fixture with this label for a uuid primary key
/// (`ActiveRecord::FixtureSet.identify(label, :uuid)`): a version-5 UUID of the label in
/// `Digest::UUID::OID_NAMESPACE`.
#[must_use]
pub fn identify_uuid(label: &str) -> uuid::Uuid {
    uuid::Uuid::new_v5(&uuid::Uuid::NAMESPACE_OID, label.as_bytes())
}

/// CRC-32 (IEEE), as zlib computes it.
fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (!(crc & 1)).wrapping_add(1);
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

/// A callback `Fixtures` runs once after its load commits.
#[derive(Clone)]
struct CommitHook(std::sync::Arc<dyn Fn() + Send + Sync>);

impl std::fmt::Debug for CommitHook {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CommitHook")
    }
}

/// A set of fixture tables, built up by [`table`](Self::table) and written by [`load`](Self::load).
#[derive(Clone, Debug, Default)]
pub struct Fixtures {
    tables: Vec<TableSet>,
    /// Model-less join tables ([`join_table`](Self::join_table)), written after `tables`.
    joins: Vec<JoinSet>,
    now: Option<Timestamp>,
    chunking: Chunking,
    commit_hooks: Vec<CommitHook>,
    template: Option<TemplateHook>,
}

/// The closure behind [`Fixtures::with_template`].
#[derive(Clone)]
struct TemplateHook(TemplateFn);

type TemplateFn = std::sync::Arc<dyn Fn(&str) -> Result<String> + Send + Sync>;

impl std::fmt::Debug for TemplateHook {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TemplateHook")
    }
}

/// A fixture file for a join table that has no model.
#[derive(Clone, Debug)]
struct JoinSet {
    table: &'static str,
    /// `(key in the YAML, column it fills)`: the key's value is a label.
    refs: Vec<(&'static str, &'static str)>,
    rows: Vec<Row>,
}

/// See [`TableSet::custom_keys`].
#[derive(Clone, Debug)]
struct CustomKey {
    key: &'static str,
    target_column: &'static str,
    target_primary_key: String,
    foreign_key: String,
    target_model: &'static str,
}

impl CustomKey {
    /// Rails' `TableRow::PrimaryKeyError` message.
    fn message(&self, label: &str, value: &str) -> String {
        let Self {
            key,
            target_column,
            target_primary_key,
            foreign_key,
            target_model,
        } = self;
        format!(
            "Unable to set {key} to {value} because the association has a\n\
             custom primary key ({target_column}) that does not match the\n\
             associated table's primary key ({target_primary_key}).\n\n\
             To fix this, change your fixture from\n\n{label}:\n  {key}: {value}\n\nto\n\n\
             {label}:\n  {foreign_key}: **value**\n\n\
             where **value** is the {target_column} value for the\n\
             associated {target_model} record.\n"
        )
    }
}

#[derive(Clone, Debug)]
struct TableSet {
    /// The set's name: its file's, or the table's for YAML given as text.
    name: String,
    table: &'static str,
    model: &'static str,
    columns: &'static [ColumnInfo],
    created: &'static [&'static str],
    updated: &'static [&'static str],
    /// `#[model(record_timestamps = false)]`: the timestamp columns are not filled in.
    record_timestamps: bool,
    /// `(key in the YAML, column it fills)`.
    refs: Vec<(&'static str, Vec<&'static str>)>,
    /// A `refer`red `belongs_to` whose target column is not the target's primary key (Rails
    /// `PrimaryKeyError`): `(key in the YAML, target column, target primary key, foreign key,
    /// target model)`. A label under such a key is refused.
    custom_keys: Vec<CustomKey>,
    /// `has_and_belongs_to_many`: `(key in the YAML, join table, owner column, target column)`.
    /// `(key in the YAML, join table, [(join column, owner column)], target column)`: the owner
    /// columns are the owner's key, several for a composite key (Rails' array `lhs_key`).
    habtm: Vec<(
        &'static str,
        &'static str,
        Vec<(&'static str, &'static str)>,
        &'static str,
    )>,
    /// `#[polymorphic]`: `(key in the YAML, type column, id column)`.
    morphs: Vec<(&'static str, &'static str, &'static str)>,
    /// Integer enum names: `(column, [(name, stored)])`.
    enums: Vec<(&'static str, Vec<(&'static str, EnumStored)>)>,
    /// `encrypted::<S>(table, column)`: the column's value is encrypted before it is written.
    encrypted: Vec<(&'static str, EncryptFn)>,
    /// The `_fixture: model_class:` the file named.
    config_class: Option<String>,
    rows: Vec<Row>,
}

#[derive(Clone, Debug)]
struct Row {
    label: String,
    values: Values,
}

/// A row's keys and values in the order the file gives them (Rails' fixture hash keeps the
/// YAML order, and `FixtureSet#each` / `table_rows` show it).
#[derive(Clone, Debug, Default)]
struct Values(Vec<(String, Yaml)>);

impl Values {
    fn get(&self, key: &str) -> Option<&Yaml> {
        self.0.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    fn contains_key(&self, key: &str) -> bool {
        self.0.iter().any(|(k, _)| k == key)
    }

    fn keys(&self) -> impl Iterator<Item = &String> {
        self.0.iter().map(|(k, _)| k)
    }

    /// Set `key`: in place when present, else at the end (a Ruby `Hash#[]=`).
    fn insert(&mut self, key: String, value: Yaml) {
        match self.0.iter_mut().find(|(k, _)| *k == key) {
            Some(slot) => slot.1 = value,
            None => self.0.push((key, value)),
        }
    }

    /// Remove `key` and return its value (a Ruby `Hash#delete`).
    fn remove(&mut self, key: &str) -> Option<Yaml> {
        let at = self.0.iter().position(|(k, _)| k == key)?;
        Some(self.0.remove(at).1)
    }
}

impl<'a> IntoIterator for &'a Values {
    type Item = &'a (String, Yaml);
    type IntoIter = std::slice::Iter<'a, (String, Yaml)>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl IntoIterator for Values {
    type Item = (String, Yaml);
    type IntoIter = std::vec::IntoIter<(String, Yaml)>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

#[loco_orm_macros::terminals]
impl Fixtures {
    /// No tables yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Run `hook` once after the fixtures' transaction commits ([`load_atomic`](Self::load_atomic),
    /// its own or the caller's it joins). It does not run when
    /// the load fails or the transaction rolls back. Rails: `after_commit` callbacks of the
    /// records a fixture load touches fire once, after the outer transaction.
    #[must_use]
    pub fn after_commit(mut self, hook: impl Fn() + Send + Sync + 'static) -> Self {
        self.commit_hooks
            .push(CommitHook(std::sync::Arc::new(hook)));
        self
    }

    /// [`load`](Self::load) in its own transaction, or in the open one it joins, then fire the
    /// [`after_commit`](Self::after_commit) hooks once when that transaction commits. A failed
    /// load rolls back everything and fires nothing.
    #[track_caller]
    pub fn load_atomic(
        &self,
    ) -> crate::exec::Run<
        impl std::future::Future<Output = Result<usize>> + Send + '_,
        crate::exec::PrimaryOnly<crate::exec::MultiStatement>,
    > {
        crate::exec::Run::__new(async move {
            crate::exec::transaction(async |tx: &crate::exec::Current| {
                let count = self.load_on(Erased::new(tx)).await?;
                if let Some(tx) = tx.__tx_ref() {
                    for hook in &self.commit_hooks {
                        let hook = hook.0.clone();
                        tx.after_commit(move || hook());
                    }
                }
                Ok(count)
            })
            .await
        })
    }

    /// Rails runs fixture files through ERB before reading the YAML. Here, every `<%= expression
    /// %>` tag of a file given to [`table`](Self::table) (and [`table_in`](Self::table_in),
    /// [`table_file`](Self::table_file)) after this call is replaced by what `hook` returns for the
    /// trimmed expression text; the result is then read as YAML, so a tag may expand to a single
    /// value or to whole rows. There is no scripting: `<% .. %>` (no `=`) is refused, and an error
    /// from `hook` fails the table. `$LABEL` still works inside the values and is replaced per row.
    #[must_use]
    pub fn with_template(
        mut self,
        hook: impl Fn(&str) -> Result<String> + Send + Sync + 'static,
    ) -> Self {
        self.template = Some(TemplateHook(std::sync::Arc::new(hook)));
        self
    }

    /// Write at most `rows` rows per `INSERT` (see [`Chunking`]).
    #[must_use]
    pub const fn chunk_rows(mut self, rows: usize) -> Self {
        self.chunking.max_rows = Some(rows);
        self
    }

    /// Keep each `INSERT` under about `bytes` (SQL text plus text values; see [`Chunking`]).
    #[must_use]
    pub const fn chunk_bytes(mut self, bytes: usize) -> Self {
        self.chunking.max_bytes = Some(bytes);
        self
    }

    /// The time `created_at` and `updated_at` get (default: the connection's clock at load).
    #[must_use]
    pub const fn at(mut self, now: Timestamp) -> Self {
        self.now = Some(now);
        self
    }

    /// Add `M`'s table from this YAML text: a map of label to a map of column to value. Reading the
    /// YAML is the only thing done here; columns and values are checked at [`load`](Self::load).
    pub fn table<M: Model>(self, yaml: &str) -> Result<Self> {
        let expanded = self.expand(M::TABLE, yaml)?;
        let yaml = expanded.as_str();
        let (rows, model_class) = parse(M::TABLE, yaml, None)?;
        self.push_table::<M>(M::TABLE, rows, model_class, true)
    }

    /// [`table`](Self::table) with the model the caller names winning over the file's
    /// `_fixture: model_class:` (Rails' `set_fixture_class bad_posts: Post`, which prevails
    /// over a file that names another class). `table` rejects a file naming a different model.
    pub fn table_as<M: Model>(self, yaml: &str) -> Result<Self> {
        let expanded = self.expand(M::TABLE, yaml)?;
        let (rows, model_class) = parse(M::TABLE, expanded.as_str(), None)?;
        self.push_table::<M>(M::TABLE, rows, model_class, false)
    }

    fn push_table<M: Model>(
        mut self,
        name: &str,
        rows: Vec<Row>,
        model_class: Option<String>,
        strict: bool,
    ) -> Result<Self> {
        let config_class = model_class.clone();
        if let Some(class) = model_class.filter(|_| strict) {
            let last = |name: &str| name.rsplit("::").next().unwrap_or(name).to_string();
            if last(&class) != last(M::NAME) {
                return Err(Error::Configuration(format!(
                    "fixtures {}: `_fixture: model_class: {class}` is not {}; the model is the type \
                     passed to `table`",
                    M::TABLE,
                    M::NAME
                )));
            }
        }
        self.tables.push(TableSet {
            name: name.to_owned(),
            table: M::TABLE,
            model: M::NAME,
            columns: M::COLUMNS,
            created: M::CREATED_AT,
            updated: M::UPDATED_AT,
            record_timestamps: M::RECORD_TIMESTAMPS,
            refs: Vec::new(),
            custom_keys: Vec::new(),
            habtm: Vec::new(),
            morphs: Vec::new(),
            enums: Vec::new(),
            encrypted: Vec::new(),
            config_class,
            rows,
        });
        Ok(self)
    }

    /// Add the fixture file of the join table of a `has_and_belongs_to_many` `relation`, a table
    /// that has no model (Rails' `categories_posts.yml`): a map of label to a map of column to
    /// value. The table is the one the relation names (`Post::cats` for `cats_posts`). Columns
    /// are not checked against a model, so a scalar is written as its YAML type (integer, float,
    /// boolean, string, null); a key made a label with [`join_source_ref`](Self::join_source_ref)
    /// or [`join_target_ref`](Self::join_target_ref) is written as [`identify`]. `created_at` /
    /// `updated_at` / `created_on` / `updated_on` columns the table has are filled with the load
    /// time unless the row gives them. The rows are written after every model table, and
    /// [`clear`](Self::clear) empties the table before the model tables.
    pub fn join_table<R: Relation>(mut self, relation: R, yaml: &str) -> Result<Self> {
        let table = join_table_of(relation);
        let expanded = self.expand(table, yaml)?;
        let yaml = expanded.as_str();
        let (rows, _) = parse(table, yaml, None)?;
        self.joins.push(JoinSet {
            table,
            refs: Vec::new(),
            rows,
        });
        Ok(self)
    }

    /// [`join_table`](Self::join_table), reading `<dir>/<join table>.yml`.
    pub fn join_table_in<R: Relation>(
        self,
        relation: R,
        dir: impl AsRef<std::path::Path>,
    ) -> Result<Self> {
        let path = dir
            .as_ref()
            .join(format!("{}.yml", join_table_of(relation)));
        let text = std::fs::read_to_string(&path).map_err(|e| {
            Error::Configuration(format!("fixtures: cannot read {}: {e}", path.display()))
        })?;
        self.join_table(relation, &text)
    }

    /// In the join table of `relation`, make the YAML key `key` a label of the relation's own
    /// model: `post: welcome` writes the join column that points at the source (`post_id` for
    /// `Post::cats`) as <code>[identify]("welcome")</code>, the id the model fixture of that label got.
    #[must_use]
    pub fn join_source_ref<R: Relation>(self, relation: R, key: &'static str) -> Self {
        let column = habtm_columns::<R>().0;
        self.join_ref_to(relation, key, column)
    }

    /// [`join_source_ref`](Self::join_source_ref) for the join column that points at the relation's
    /// target (`cat_id` for `Post::cats`): `cat: general` writes it as <code>[identify]("general")</code>.
    #[must_use]
    pub fn join_target_ref<R: Relation>(self, relation: R, key: &'static str) -> Self {
        let column = habtm_columns::<R>().1;
        self.join_ref_to(relation, key, column)
    }

    #[allow(clippy::panic, reason = "documented call-order contract")]
    fn join_ref_to<R: Relation>(
        mut self,
        relation: R,
        key: &'static str,
        column: &'static str,
    ) -> Self {
        let table = join_table_of(relation);
        let set = self
            .joins
            .iter_mut()
            .rev()
            .find(|j| j.table == table)
            // reason: a builder call-order contract (documented on the method), a programming error in test setup, never request data
            .unwrap_or_else(|| panic!("fixtures: `join_*_ref({table}.{key})` before `join_table`"));
        set.refs.push((key, column));
        self
    }

    /// [`table`](Self::table), reading `<dir>/<table>.yml`.
    pub fn table_in<M: Model>(self, dir: impl AsRef<std::path::Path>) -> Result<Self> {
        let path = dir.as_ref().join(format!("{}.yml", M::TABLE));
        self.table_file::<M>(path)
    }

    /// [`table`](Self::table), reading the file at `path`, which may sit in a subdirectory
    /// (`fixtures/blog/posts.yml`): the file name has no bearing on the table, `M` does. A
    /// malformed file is an error naming the path, as Rails' `FixtureSet::File` does
    /// (`fixture is not a hash: <path>`).
    pub fn table_file<M: Model>(self, path: impl AsRef<std::path::Path>) -> Result<Self> {
        let path = path.as_ref();
        let text = std::fs::read_to_string(path).map_err(|e| {
            Error::Configuration(format!("fixtures: cannot read {}: {e}", path.display()))
        })?;
        let text = self.expand(M::TABLE, &text)?;
        let (rows, model_class) = parse(M::TABLE, &text, Some(path))?;
        self.push_table::<M>(&file_name(path.file_stem()), rows, model_class, true)
    }

    /// One table from every `*.yml` file under `dir`, at any depth (Rails reads
    /// `fixtures/<table>/**/*.yml` into one set, whatever the files are called). Files are read
    /// in path order; a label given twice keeps its first position and its last row. No file
    /// is an error, as in Rails (`No fixture files found for <table>`).
    pub fn table_dir<M: Model>(self, dir: impl AsRef<std::path::Path>) -> Result<Self> {
        let mut files = Vec::new();
        collect_yml(dir.as_ref(), &mut files).map_err(|e| {
            Error::Configuration(format!(
                "fixtures: cannot read {}: {e}",
                dir.as_ref().display()
            ))
        })?;
        if files.is_empty() {
            return Err(Error::Configuration(format!(
                "No fixture files found for {}",
                M::TABLE
            )));
        }
        files.sort();
        self.table_files::<M>(&file_name(dir.as_ref().file_name()), files)
    }

    /// The fixture set `name` under `root`, as Rails' `fixtures :name` reads it
    /// (`FixtureSet#read_fixture_files`): every `*.yml` under `root/name/` at any depth, then
    /// `root/name.yml`, into one table for `M`. Neither present is an error (`No fixture files
    /// found for <name>`).
    pub fn table_named<M: Model>(
        self,
        root: impl AsRef<std::path::Path>,
        name: &str,
    ) -> Result<Self> {
        let root = root.as_ref();
        let mut files = Vec::new();
        let dir = root.join(name);
        if dir.is_dir() {
            collect_yml(&dir, &mut files).map_err(|e| {
                Error::Configuration(format!("fixtures: cannot read {}: {e}", dir.display()))
            })?;
            files.sort();
        }
        let file = root.join(format!("{name}.yml"));
        if file.is_file() {
            files.push(file);
        }
        if files.is_empty() {
            return Err(Error::Configuration(format!(
                "No fixture files found for {name}"
            )));
        }
        self.table_files::<M>(name, files)
    }

    /// One table for `M` from `files`, read in order; a label given twice keeps its first
    /// position and its last row.
    fn table_files<M: Model>(self, name: &str, files: Vec<std::path::PathBuf>) -> Result<Self> {
        let mut rows: Vec<Row> = Vec::new();
        let mut model_class = None;
        for file in files {
            let text = std::fs::read_to_string(&file).map_err(|e| {
                Error::Configuration(format!("fixtures: cannot read {}: {e}", file.display()))
            })?;
            let text = self.expand(M::TABLE, &text)?;
            let (found, class) = parse(M::TABLE, &text, Some(&file))?;
            model_class = model_class.or(class);
            for row in found {
                match rows.iter_mut().find(|r| r.label == row.label) {
                    Some(existing) => *existing = row,
                    None => rows.push(row),
                }
            }
        }
        self.push_table::<M>(name, rows, model_class, true)
    }

    fn expand(&self, table: &str, text: &str) -> Result<String> {
        if !text.contains("<%") {
            return Ok(text.to_string());
        }
        match &self.template {
            Some(hook) => expand_template(table, text, &*hook.0),
            None => expand_template(table, text, &|expr| {
                Err(Error::Configuration(format!(
                    "ERB is not supported for `<%= {expr} %>`: use `$LABEL`, a loop variable, or Fixtures::with_template"
                )))
            }),
        }
    }

    /// The set of `C`'s table, for the per-column builder call `call`.
    #[allow(clippy::panic, reason = "documented call-order contract")]
    fn column_set<C: crate::model::Column>(&mut self, call: &str) -> (&mut TableSet, &'static str) {
        let (table, column) = (<C::Model as Model>::TABLE, C::NAME);
        let set = self.tables.iter_mut().rev().find(|t| t.table == table);
        // reason: a builder call-order contract (documented on the method), a programming error in test setup, never request data
        let set =
            set.unwrap_or_else(|| panic!("fixtures: `{call}({table}.{column})` before its table"));
        (set, column)
    }

    /// Let the YAML name an integer enum's variants: with `#[db_enum(int)]` on `Status`,
    /// `enum_names(Post::status, &[("active", Status::Active)])` lets a row say
    /// `status: active` for the stored integer, as Rails' fixtures do for `enum`. The column
    /// is the typed constant; an integer in the YAML still works.
    #[must_use]
    pub fn enum_names<C: crate::model::Column, E: DbIntEnum>(
        mut self,
        _column: C,
        names: &[(&'static str, E)],
    ) -> Self {
        let (set, column) = self.column_set::<C>("enum_names");
        set.enums.push((
            column,
            names
                .iter()
                .map(|(n, v)| (*n, EnumStored::Int(v.as_int())))
                .collect(),
        ));
        self
    }

    /// [`enum_names`](Self::enum_names) for an enum with a name for NULL (Rails'
    /// `enum :last_read, { unread: 0, forgotten: nil }`): `None` stands for NULL.
    #[must_use]
    pub fn enum_names_nullable<C: crate::model::Column, E: DbIntEnum>(
        mut self,
        _column: C,
        names: &[(&'static str, Option<E>)],
    ) -> Self {
        let (set, column) = self.column_set::<C>("enum_names_nullable");
        set.enums.push((
            column,
            names
                .iter()
                .map(|(n, v)| {
                    (
                        *n,
                        v.as_ref()
                            .map_or(EnumStored::Null, |v| EnumStored::Int(v.as_int())),
                    )
                })
                .collect(),
        ));
        self
    }

    /// [`enum_names`](Self::enum_names) for a boolean enum (Rails'
    /// `enum :boolean_status, { enabled: true, disabled: false }`): the values are the variants of a
    /// `#[db_enum(bool)]`, or `true` and `false`.
    #[must_use]
    pub fn enum_names_bool<C: crate::model::Column, E: DbBoolEnum>(
        mut self,
        _column: C,
        names: &[(&'static str, E)],
    ) -> Self {
        let (set, column) = self.column_set::<C>("enum_names_bool");
        set.enums.push((
            column,
            names
                .iter()
                .map(|(n, v)| (*n, EnumStored::Bool(v.as_bool())))
                .collect(),
        ));
        self
    }

    /// Encrypt the column `column` (`Book::name`) on load, as Rails does for an attribute
    /// declared `encrypts`: the YAML holds the plaintext (a scalar, or a mapping/list for a JSON
    /// value, written as JSON) and the row gets what `Encrypted<S>` would store, so the model
    /// reads the plaintext back and a deterministic `S` answers equality filters. The model's
    /// table must already be a table of the set.
    #[must_use]
    pub fn encrypted<S: crate::encryption::Scheme>(
        self,
        column: impl crate::model::Column,
    ) -> Self {
        self.encrypt_column::<S, _>(column)
    }

    fn encrypt_column<S: crate::encryption::Scheme, C: crate::model::Column>(
        mut self,
        _column: C,
    ) -> Self {
        let (set, column) = self.column_set::<C>("encrypted");
        set.encrypted.push((column, |text| {
            crate::encryption::Encrypted::<S>::new(text).to_bind()
        }));
        self
    }

    /// [`encrypted`](Self::encrypted) for a `json` column: the YAML mapping is encrypted as a JSON
    /// document and stored as the column's JSON value (`EncryptedDocument`).
    #[must_use]
    #[allow(clippy::used_underscore_binding, reason = "type witness, never read")]
    pub fn encrypted_document<S: crate::encryption::Scheme>(
        mut self,
        _column: impl crate::model::Column,
    ) -> Self {
        fn set_of<'a, C: crate::model::Column>(
            f: &'a mut Fixtures,
            _: &C,
        ) -> (&'a mut TableSet, &'static str) {
            f.column_set::<C>("encrypted_document")
        }
        let (set, column) = set_of(&mut self, &_column);
        set.encrypted.push((column, |text| {
            let doc = serde_json::from_str::<serde_json::Value>(text)
                .unwrap_or_else(|_| serde_json::Value::String(text.to_owned()));
            crate::encryption::EncryptedDocument::<serde_json::Value, S>::new(doc).to_bind()
        }));
        self
    }

    /// Make the key named like the `belongs_to` `relation` a label reference: `author: david`
    /// writes `author_id` as <code>[identify]("david")</code>. The relation's source model must already
    /// be a table of the set.
    #[must_use]
    #[allow(clippy::panic, reason = "documented call-order contract")]
    #[allow(clippy::missing_panics_doc, reason = "test helper; panics by design")]
    pub fn refer<R: Relation>(mut self, relation: R) -> Self {
        let columns = foreign_key_columns(relation);
        let set = self
            .tables
            .iter_mut()
            .rev()
            .find(|t| t.table == <R::Source as Model>::TABLE)
            .unwrap_or_else(|| {
                // reason: a builder call-order contract (documented on the method), a programming error in test setup, never request data
                panic!(
                    "fixtures: `refer({})` before `table::<{}>()`",
                    R::NAME,
                    <R::Source as Model>::NAME
                )
            });
        assert!(
            R::KIND == "belongs_to" && !columns.is_empty(),
            "fixtures: `refer({})` needs a belongs_to",
            R::NAME
        );
        if columns.as_slice() != [R::NAME] {
            // A key named like its own foreign key column is a plain value (Rails ignores the
            // association then).
            let to = R::hops()
                .into_iter()
                .next()
                .map(|hop| hop.to_cols())
                .unwrap_or_default();
            let primary: Vec<&str> = <R::Target as Model>::COLUMNS
                .iter()
                .filter(|c| c.primary_key)
                .map(|c| c.name)
                .collect();
            if to != primary {
                // The reference holds another column than the key `identify` fills.
                set.custom_keys.push(CustomKey {
                    key: R::NAME,
                    target_column: to.first().copied().unwrap_or_default(),
                    target_primary_key: primary.join(", "),
                    foreign_key: columns.join(", "),
                    target_model: <R::Target as Model>::NAME,
                });
            }
            set.refs.push((R::NAME, columns));
        }
        self
    }

    /// Make the YAML key `key` a polymorphic reference written `label (Type)`, as Rails'
    /// `commentable: ann (Post)`: the id column gets <code>[identify]("ann")</code> and the type column
    /// gets `Type` as written. The `#[polymorphic]` field's model must already be a table of the set.
    #[must_use]
    #[allow(clippy::panic, reason = "documented call-order contract")]
    #[allow(clippy::missing_panics_doc, reason = "test helper; panics by design")]
    pub fn refer_morph<P: Morph>(mut self, key: &'static str, morph: P) -> Self {
        let _ = morph;
        assert!(
            P::ID_COLUMNS.len() == 1,
            "fixtures: `refer_morph({key})` needs a single-column key"
        );
        let set = self
            .tables
            .iter_mut()
            .rev()
            .find(|t| t.table == <P::Model as Model>::TABLE)
            .unwrap_or_else(|| {
                // reason: a builder call-order contract (documented on the method), a programming error in test setup, never request data
                panic!(
                    "fixtures: `refer_morph({key})` before `table::<{}>()`",
                    <P::Model as Model>::NAME
                )
            });
        set.morphs.push((key, P::TYPE_COLUMN, P::ID_COLUMN));
        self
    }

    /// Make the key named like the `has_and_belongs_to_many` `relation` a list of labels of the
    /// target: `projects: [rails, loco]` writes one join row per label, with both ids from
    /// [`identify`]. Rails' inline habtm fixtures; the join table needs no file of its own. A
    /// `has_many :through` a join model (`has_many :treasures, through: :parrot_treasures`)
    /// takes the same list and fills the join model's table.
    #[must_use]
    #[allow(clippy::panic, reason = "documented call-order contract")]
    #[allow(clippy::missing_panics_doc, reason = "test helper; panics by design")]
    pub fn habtm<R: Relation>(mut self, relation: R) -> Self {
        let _ = relation;
        let hops = R::hops();
        // Rails (`table_row.rb`, `HasManyThroughProxy`): a `has_and_belongs_to_many` is a
        // `has_many :through` its join table, and any `has_many :through` one join model lists
        // its targets inline the same way.
        assert!(
            (R::KIND == "has_and_belongs_to_many" || R::KIND == "has_many" && R::THROUGH)
                && hops.len() == 2,
            "fixtures: `habtm({})` needs a has_and_belongs_to_many or a has_many :through one join model",
            R::NAME
        );
        let set = self
            .tables
            .iter_mut()
            .rev()
            .find(|t| t.table == <R::Source as Model>::TABLE)
            .unwrap_or_else(|| {
                // reason: a builder call-order contract (documented on the method), a programming error in test setup, never request data
                panic!(
                    "fixtures: `habtm({})` before `table::<{}>()`",
                    R::NAME,
                    <R::Source as Model>::NAME
                )
            });
        let mut owner = vec![(hops[0].to_col, hops[0].from_col)];
        owner.extend(hops[0].rest.iter().map(|(from, to)| (*to, *from)));
        set.habtm
            .push((R::NAME, hops[0].to_table, owner, hops[1].from_col));
        self
    }

    /// The labels of `M`'s table, in file order.
    #[must_use]
    pub fn labels<M: Model>(&self) -> Vec<&str> {
        self.tables
            .iter()
            .filter(|t| t.table == M::TABLE)
            .flat_map(|t| t.rows.iter().map(|r| r.label.as_str()))
            .collect()
    }

    /// The names of the fixture sets, sorted, each once (Rails `fixture_table_names`). A set read
    /// from a file has the file's name without `.yml` and its folder, `table_named` the name it was
    /// given, `table_dir` the folder's; a set given as YAML text and a join table have the table's.
    #[must_use]
    pub fn names(&self) -> Vec<&str> {
        let sets = self.tables.iter().map(|t| t.name.as_str());
        let mut names: Vec<&str> = sets.chain(self.joins.iter().map(|j| j.table)).collect();
        names.sort_unstable();
        names.dedup();
        names
    }

    /// The name of `M`'s fixture set (Rails `FixtureSet#name`): `collections` for a `Course` read
    /// from `collections.yml`, whatever its table; see [`names`](Self::names). `None` when `M` has no
    /// set.
    #[must_use]
    pub fn name<M: Model>(&self) -> Option<&str> {
        self.tables
            .iter()
            .find(|t| t.table == M::TABLE)
            .map(|t| t.name.as_str())
    }

    /// Every table [`clear`](Self::clear) empties.
    fn cleared_tables(&self) -> Vec<&'static str> {
        let joins = self.tables.iter().flat_map(|t| t.habtm.iter().map(|h| h.1));
        joins
            .chain(self.joins.iter().map(|j| j.table))
            .chain(self.tables.iter().map(|t| t.table))
            .collect()
    }

    /// The table `M`'s fixture set was read for (Rails `FixtureSet#table_name`): the model's
    /// own table, whatever the file or the set was named. `None` when `M` has no set.
    #[must_use]
    pub fn table_name<M: Model>(&self) -> Option<&'static str> {
        self.tables
            .iter()
            .find(|t| t.table == M::TABLE)
            .map(|t| t.table)
    }

    /// The `_fixture: model_class:` that `M`'s file named (Rails `FixtureSet::File#model_class`).
    #[must_use]
    pub fn config_model_class<M: Model>(&self) -> Option<&str> {
        self.tables
            .iter()
            .find(|t| t.table == M::TABLE)
            .and_then(|t| t.config_class.as_deref())
    }

    /// The raw value of `column` in the row labelled `label` of `M`'s table, as read from the
    /// file (Rails `FixtureSet::File#each` yields each row's hash): `None` when the row or the
    /// key is absent. Scalars are integers, floats, booleans or strings; anything else is `null`.
    #[must_use]
    pub fn raw_value<M: Model>(
        &self,
        label: &str,
        column: impl AsRef<str>,
    ) -> Option<serde_json::Value> {
        let row = self
            .tables
            .iter()
            .filter(|t| t.table == M::TABLE)
            .flat_map(|t| t.rows.iter())
            .find(|r| r.label == label)?;
        let value = row.values.get(column.as_ref())?;
        Some(match value {
            Yaml::Bool(b) => serde_json::Value::Bool(*b),
            Yaml::Number(n) => n
                .as_i64()
                .map(serde_json::Value::from)
                .or_else(|| n.as_f64().map(serde_json::Value::from))
                .unwrap_or(serde_json::Value::Null),
            Yaml::String(s) => serde_json::Value::String(s.clone()),
            _ => serde_json::Value::Null,
        })
    }

    /// The rows [`load`](Self::load) writes for `M`'s fixture set, as Rails'
    /// `FixtureSet#table_rows` shows them: `M`'s table first, then each join table its inline
    /// `habtm` lists fill, in the order met. A row keeps the file's keys in file order with what
    /// Rails' `TableRow` does to them: missing timestamp columns appended with `now` (unless the
    /// model turns timestamps off), `$LABEL` interpolated, a missing primary key appended as
    /// [`identify`] (or [`composite_identify`] / [`identify_uuid`]), enum names replaced by the
    /// stored value, a `refer`red label replaced by its foreign key(s) appended at the end (a
    /// polymorphic one by its type and then its id), an inline `habtm` list removed. A join row is
    /// `{target key, owner key}`; the timestamp columns a join table happens to have are only known
    /// to the database and are filled at load. Values are JSON (a binary value is its base64 text).
    pub fn table_rows<M: Model>(
        &self,
        now: Timestamp,
    ) -> Result<Vec<(&'static str, Vec<FixtureRow>)>> {
        let mut tables: Vec<(&'static str, Vec<FixtureRow>)> = vec![(M::TABLE, Vec::new())];
        for set in self.tables.iter().filter(|t| t.table == M::TABLE) {
            for row in &set.rows {
                let (own, joins) = set.table_row(row, now)?;
                tables[0].1.push(own);
                for (join, join_row) in joins {
                    match tables.iter_mut().find(|(t, _)| *t == join) {
                        Some((_, rows)) => rows.push(join_row),
                        None => tables.push((join, vec![join_row])),
                    }
                }
            }
        }
        Ok(tables)
    }

    /// Write every row, table by table in the order added, and return how many rows were written
    /// (the fixture rows and the join rows their inline lists add). A table's rows share
    /// multi-row `INSERT`s (see [`Chunking`]).
    ///
    /// All of it is one transaction, or a savepoint of the open one: a failed load leaves the
    /// tables as they were.
    pub async fn load<E: Primary>(&self, db: &E) -> Result<usize> {
        atomically(Erased::new(db), async |tx| {
            self.load_on(Erased::new(tx)).await
        })
        .await
    }

    #[boxed]
    async fn load_on(&self, db: Erased<'_>) -> Result<usize> {
        let now = self.now.unwrap_or_else(|| db.now());
        disable_referential_integrity(db).await?;
        let (statements, rows) = self.statements(db, now).await?;
        let statements = batch_for_postgres(statements, db.dialect());
        for statement in statements {
            db.__execute(statement).await?;
        }
        restore_referential_integrity(db).await?;
        let mine: Vec<&str> = self.tables.iter().map(|t| t.table).collect();
        check_foreign_keys(db, &mine).await?;
        if db.dialect() == Dialect::Postgres {
            self.reset_pk_sequences(db).await?;
        }
        Ok(rows)
    }

    /// The statements [`Self::load`] runs, in order (fixture rows, habtm join rows, join table rows),
    /// and the number of rows they write.
    async fn statements(&self, db: Erased<'_>, now: Timestamp) -> Result<(Vec<Statement>, usize)> {
        let mut inserts = Vec::new();
        for set in &self.tables {
            set.check_columns()?;
            for row in &set.rows {
                inserts.push(set.insert(row, now)?);
            }
        }
        let mut rows = inserts.len();
        // Rails' `insert_fixtures_set`: one multi-row `INSERT` per table.
        let mut statements = group_inserts(inserts, self.chunking, db.dialect());
        let stamps = self.join_stamps(db).await?;
        for set in &self.tables {
            for row in &set.rows {
                let joins = set.joins(row, db.dialect(), now, &stamps)?;
                rows += joins.len();
                statements.extend(joins);
            }
        }
        for set in &self.joins {
            let extra = join_timestamp_columns(db, set.table).await?;
            for row in &set.rows {
                statements.push(set.insert(row, db.dialect(), now, &extra)?);
                rows += 1;
            }
        }
        Ok((statements, rows))
    }

    /// The timestamp columns of each habtm join table of the fixture tables, by table.
    async fn join_stamps(&self, db: Erased<'_>) -> Result<BTreeMap<&str, Vec<String>>> {
        let mut stamps: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        for set in &self.tables {
            for (_, join, ..) in &set.habtm {
                if !stamps.contains_key(join) {
                    stamps.insert(join, join_timestamp_columns(db, join).await?);
                }
            }
        }
        Ok(stamps)
    }

    /// The Postgres tail of [`Self::load`]: each serial sequence of a loaded table moved past its ids.
    async fn reset_pk_sequences(&self, db: Erased<'_>) -> Result<()> {
        // Rows were written with explicit ids, so each serial sequence is moved to the
        // largest id: the next plain insert must not collide (Rails' `reset_pk_sequence!`).
        for set in &self.tables {
            let keys: Vec<&ColumnInfo> = set.columns.iter().filter(|c| c.primary_key).collect();
            let [key] = keys.as_slice() else { continue };
            if !matches!(key.logical, LogicalType::BigInt | LogicalType::Integer) {
                continue;
            }
            db.__execute(Statement::new(
                reset_sequence_sql(set.table, key.name),
                Vec::new(),
            ))
            .await?;
        }
        Ok(())
    }

    /// Delete every row of the fixture tables and their habtm join tables (Rails clears a
    /// table before writing its fixtures). Children go first: tables in reverse order. One
    /// transaction, as [`load`](Self::load).
    pub async fn clear<E: Primary>(&self, db: &E) -> Result<()> {
        atomically(Erased::new(db), async |tx| {
            self.clear_on(Erased::new(tx)).await
        })
        .await
    }

    #[boxed]
    async fn clear_on(&self, db: Erased<'_>) -> Result<()> {
        disable_referential_integrity(db).await?;
        let mut joins: Vec<&str> = Vec::new();
        for set in &self.tables {
            for (_, join, ..) in &set.habtm {
                if !joins.contains(join) {
                    joins.push(join);
                }
            }
        }
        for set in self.joins.iter().rev() {
            db.__execute(plain(&format!("DELETE FROM {}", ident(set.table))))
                .await?;
        }
        for join in joins {
            db.__execute(plain(&format!("DELETE FROM {}", ident(join))))
                .await?;
        }
        for set in self.tables.iter().rev() {
            db.__execute(plain(&format!("DELETE FROM {}", ident(set.table))))
                .await?;
        }
        restore_referential_integrity(db).await?;
        Ok(())
    }

    /// The row labelled `label`: `Model::find` of the `id` the row gives, else of `identify(label)`. The record's
    /// type names the model: `let david: Author = fixtures.get("david")`, or `get::<Author>("david")`. Strict
    /// loading is off for it (Rails `FixtureSet#find`), so for a model declared `strict_loading_by_default` the type
    /// is its [`OfFixture`](Model::OfFixture): [`Fixture::fixture`] needs only the model.
    pub async fn get<R, E>(&self, label: &str, db: &E) -> Result<R>
    where
        R: FixtureRecord,
        R::Model: Keyed<Key = Id<R::Model>>,
        E: Executor,
    {
        let found = self
            .tables
            .iter()
            .filter(|t| t.table == <R::Model>::TABLE)
            .find_map(|t| t.rows.iter().find(|r| r.label == label).map(|r| (t, r)));
        let row = found.map(|(_, r)| r);
        let Some(row) = row else {
            // Rails: `StandardError`, "No fixture named 'x' found for fixture set 'topics'".
            return Err(Error::not_found_where(
                <R::Model>::NAME,
                Some(format!(
                    "No fixture named '{label}' found for fixture set '{}'",
                    <R::Model>::TABLE
                )),
            ));
        };
        // Rails' `Fixture#find` reads the key from the row: a row that gives its `id` is found
        // by it, any other by the label's hash.
        let given = row
            .values
            .get(<R::Model>::KEY_COLUMN)
            .and_then(scalar_text)
            .and_then(|text| text.parse::<i64>().ok());
        // Rails: `model_class.unscoped { model_class.find(..) }`: a default scope does not hide a fixture.
        <R::Model>::unscoped()
            .__in_find(Id::new(given.unwrap_or_else(|| identify(label))), db)
            .await
            .map(R::of_fixture)
    }

    /// The key tuple of the composite-key row labelled `label`: each key column's value as the
    /// row gives it, else Rails' `composite_identify` for that column (a partially filled
    /// fixture, `test_generates_composite_primary_key_for_partially_filled_fixtures`).
    pub fn composite_key<M>(&self, label: &str) -> Result<M::Key>
    where
        M: Keyed,
    {
        let found = self
            .tables
            .iter()
            .filter(|t| t.table == M::TABLE)
            .find_map(|t| t.rows.iter().find(|r| r.label == label).map(|r| (t, r)));
        let row = found.map(|(_, r)| r);
        let Some(row) = row else {
            return Err(Error::Configuration(format!(
                "fixtures: no `{label}` in the {} fixtures",
                M::TABLE
            )));
        };
        let generated = composite_identify(label, M::KEY_COLUMNS.len());
        let parts = M::KEY_COLUMNS
            .iter()
            .zip(generated)
            .map(|(column, generated)| {
                // A `belongs_to` label on one key column (`author: great`) is written as
                // `identify(label)` (Rails' `table_row.rb` replaces the generated part).
                let referred = found.and_then(|(table, row)| {
                    table
                        .refs
                        .iter()
                        .find(|(_, columns)| columns.as_slice() == [*column])
                        .and_then(|(key, _)| row.values.get(key))
                        .and_then(scalar_text)
                        .map(|label| identify(&label).to_string())
                });
                let text = referred
                    .or_else(|| row.values.get(column).and_then(scalar_text))
                    .unwrap_or_else(|| generated.to_string());
                crate::model::column_info(M::COLUMNS, column)
                    .and_then(|info| key_part(info.logical, &text))
                    .ok_or_else(|| {
                        Error::Configuration(format!(
                            "fixtures: `{text}` is no key for `{column}` of `{label}` in the {} fixtures",
                            M::TABLE
                        ))
                    })
            })
            .collect::<Result<Vec<_>>>()?;
        <M::Key as SqlType>::from_bind(&Bind::Row(parts)).ok_or_else(|| {
            Error::Configuration(format!("fixtures: `{}` has no composite key", M::TABLE))
        })
    }

    /// The row of a composite-key model labelled `label` (Rails `cpk_orders(:label)`); a default scope does not hide
    /// it, as with [`get`](Self::get).
    pub async fn get_composite<R, E>(&self, label: &str, db: &E) -> Result<R>
    where
        R: FixtureRecord,
        R::Model: Keyed,
        E: Executor,
    {
        <R::Model>::unscoped()
            .__in_find(self.composite_key::<R::Model>(label)?, db)
            .await
            .map(R::of_fixture)
    }

    /// Several labelled rows, in the order given (`users(:david, :steve)`).
    pub async fn get_all<R, E>(&self, labels: &[&str], db: &E) -> Result<Vec<R>>
    where
        R: FixtureRecord,
        R::Model: Keyed<Key = Id<R::Model>>,
        E: Executor,
    {
        let mut out = Vec::with_capacity(labels.len());
        for label in labels {
            out.push(self.__in_get::<R, E>(label, db).await?);
        }
        Ok(out)
    }

    /// Every fixture row of the model, in the order the fixture file lists them.
    pub async fn all<R, E>(&self, db: &E) -> Result<Vec<R>>
    where
        R: FixtureRecord,
        R::Model: Keyed<Key = Id<R::Model>>,
        E: Executor,
    {
        let labels: Vec<String> = self
            .labels::<R::Model>()
            .into_iter()
            .map(String::from)
            .collect();
        let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
        self.__in_get_all::<R, E>(&refs, db).await
    }
}

impl Fixtures {
    /// A fingerprint of everything that decides what [`load`](Self::load) writes: the tables,
    /// their rows, the references and the pinned time.
    #[must_use]
    pub fn fingerprint(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        format!("{:?}|{:?}|{:?}", self.tables, self.joins, self.now).hash(&mut hasher);
        hasher.finish()
    }
}

impl Fixtures {
    /// Load this set into every named handle (shards with one schema, Rails' per-pool fixture
    /// load). Each load is atomic per database ([`load_atomic`](Self::load_atomic)); the
    /// databases do not commit together. Returns `(name, statements)` in the order given.
    pub async fn load_each<'a>(
        &self,
        dbs: &[(&'a str, &crate::exec::Db)],
    ) -> Result<Vec<(&'a str, usize)>> {
        let mut out = Vec::with_capacity(dbs.len());
        for (name, db) in dbs {
            let count = self.load_atomic().on(*db).await.map_err(|e| match e {
                Error::Configuration(m) => Error::Configuration(format!("[{name}] {m}")),
                other => other,
            })?;
            out.push((*name, count));
        }
        Ok(out)
    }
}

/// Fixture sets per named database (Rails' fixtures for a multi-database app: each connection
/// pool gets the tables of its own models).
///
/// ```
/// # use loco_orm::prelude::*; use loco_orm::fixtures::*; #[model] struct User { id: Id<User> } #[model] struct Dog { id: Id<Dog> }
/// # fn main() {} async fn run(users: &str, dogs: &str, primary: Db, animals: Db) -> Result<()> {
/// let sets = FixtureSets::new()
///     .on("primary", Fixtures::new().table::<User>(users)?)
///     .on("animals", Fixtures::new().table::<Dog>(dogs)?);
/// sets.load(&[("primary", &primary), ("animals", &animals)]).await?;
/// # Ok(()) }
/// ```
#[derive(Clone, Debug, Default)]
pub struct FixtureSets {
    sets: Vec<(String, Fixtures)>,
}

impl FixtureSets {
    /// No databases yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The fixtures for the database called `name`.
    #[must_use]
    pub fn on(mut self, name: &str, fixtures: Fixtures) -> Self {
        self.sets.push((name.to_owned(), fixtures));
        self
    }

    /// The fixtures for `name`.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Fixtures> {
        self.sets.iter().find(|(n, _)| n == name).map(|(_, f)| f)
    }

    /// Load each set into the handle of the same name. A set with no handle, or a handle
    /// with no set, is a [`Configuration`](Error::Configuration) error naming it (nothing is
    /// written then). Each load is atomic per database; the databases do not commit together.
    #[allow(clippy::expect_used, reason = "name checked against `dbs` above")]
    #[allow(clippy::missing_panics_doc, reason = "test helper; panics by design")]
    pub async fn load(&self, dbs: &[(&str, &crate::exec::Db)]) -> Result<Vec<(String, usize)>> {
        for (name, _) in &self.sets {
            if !dbs.iter().any(|(n, _)| n == name) {
                return Err(Error::Configuration(format!(
                    "fixtures: no database handle named `{name}`"
                )));
            }
        }
        for (name, _) in dbs {
            if self.get(name).is_none() {
                return Err(Error::Configuration(format!(
                    "fixtures: no fixtures for the database `{name}`" // reason: checked just above
                )));
            }
        }
        let mut out = Vec::with_capacity(self.sets.len());
        for (name, fixtures) in &self.sets {
            let db = dbs
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, db)| *db)
                .expect("checked above");
            let count = fixtures.load_atomic().on(db).await?;
            out.push((name.clone(), count));
        }
        Ok(out)
    }
}

/// The fingerprint of each loaded set, with the tables it wrote.
type LoadedSets = std::collections::HashMap<u64, Vec<&'static str>>;

/// Rails' `create_fixtures` cache: a fixture set already loaded into this database, and
/// unchanged since, is not loaded again. Loading a set forgets the earlier ones that share a
/// table with it, whose rows it replaces; the others stay.
///
/// One cache belongs to one database (as Rails' cache belongs to one connection). A changed
/// fixture set has a different [`fingerprint`](Fixtures::fingerprint), so it reloads;
/// [`invalidate`](Self::invalidate) forgets everything (call it when the tables were wiped
/// behind the loader's back, or the database was swapped).
#[derive(Clone, Debug, Default)]
pub struct FixtureCache {
    loaded: std::sync::Arc<std::sync::Mutex<LoadedSets>>,
}

#[loco_orm_macros::terminals]
impl FixtureCache {
    /// An empty cache.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Load `fixtures` unless this cache has already loaded this exact set. Returns the
    /// statement count, or `None` when the load was skipped. Emptying the tables and writing
    /// them is one transaction.
    pub async fn load<E: Primary>(&self, fixtures: &Fixtures, db: &E) -> Result<Option<usize>> {
        let key = fixtures.fingerprint();
        if self.lock().contains_key(&key) {
            return Ok(None);
        }
        let count = atomically(Erased::new(db), async |tx| {
            fixtures.clear_on(Erased::new(tx)).await?;
            fixtures.load_on(Erased::new(tx)).await
        })
        .await?;
        // A set that shares a table with this one has lost its rows. A load that failed took everything back.
        let tables = fixtures.cleared_tables();
        let mut loaded = self.lock();
        loaded.retain(|_, theirs| !theirs.iter().any(|table| tables.contains(table)));
        loaded.insert(key, tables);
        drop(loaded);
        Ok(Some(count))
    }

    /// Whether `fixtures` would be skipped.
    #[must_use]
    pub fn loaded(&self, fixtures: &Fixtures) -> bool {
        self.lock().contains_key(&fixtures.fingerprint())
    }

    /// Forget every loaded set; the next [`load`](Self::load) writes again.
    pub fn invalidate(&self) {
        self.lock().clear();
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, LoadedSets> {
        self.loaded
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// What [`Fixtures::get`] answers: the model itself, or for a model declared `strict_loading_by_default` its loaded
/// form with strict loading off. `#[model]` implements it.
#[diagnostic::on_unimplemented(
    message = "a fixture of `{Self}` is not read as `{Self}`",
    note = "strict loading is off for a fixture's record: for a model declared `strict_loading_by_default` use `Model::fixture(&fixtures, label)`, or the type `<Model as loco_orm::Model>::OfFixture`"
)]
pub trait FixtureRecord: Send + Sized {
    /// The model the row is read from.
    type Model: Model;

    /// The record of a fixture, from the row.
    #[doc(hidden)]
    fn of_fixture(row: Self::Model) -> Self;
}

/// Rails' fixture accessor `authors(:david)`: `Author::fixture(&fx, "david").on(&db)` is
/// [`Fixtures::get`] with the model taken from the path, so the row's type needs no annotation.
pub trait Fixture: Keyed<Key = Id<Self>> {
    /// The row of this model labelled `label` ([`Fixtures::get`]).
    fn fixture<'a>(
        fixtures: &'a Fixtures,
        label: &'a str,
    ) -> crate::exec::Run<
        impl core::future::IntoFuture<
                Output = Result<Self::OfFixture>,
                IntoFuture = impl core::future::Future<Output = Result<Self::OfFixture>> + Send + 'a,
            > + 'a,
        crate::exec::AnyExec,
    > {
        fixtures.get::<Self::OfFixture>(label)
    }
}

impl<M: Keyed<Key = Id<M>>> Fixture for M {}

/// Rails' generated fixture accessors (`users(:david)`), typed.
///
/// ```
/// # use loco_orm::prelude::*; use loco_orm::fixtures::Fixtures; #[model] struct User { id: Id<User> } #[model] struct Post { id: Id<Post> }
/// # fn main() {} async fn run(fixtures: Fixtures, db: Db) -> Result<()> {
/// loco_orm::fixture_accessors! {
///     pub struct Seeds { users: User, posts: Post }
/// }
/// let seeds = Seeds::new(fixtures);
/// seeds.load().on(&db).await?;
/// let david = seeds.users("david").on(&db).await?;
/// # Ok(()) }
/// ```
///
/// Each accessor reads the row back from the database, so it reflects any
/// change made since the load (Rails' `reload` is the default here).
#[macro_export]
macro_rules! fixture_accessors {
    ($vis:vis struct $name:ident { $($method:ident : $model:ty),+ $(,)? }) => {
        $vis struct $name($crate::fixtures::Fixtures);

        impl $name {
            /// Wrap a fixture set.
            pub fn new(fixtures: $crate::fixtures::Fixtures) -> Self {
                Self(fixtures)
            }

            /// The wrapped fixture set.
            pub fn fixtures(&self) -> &$crate::fixtures::Fixtures {
                &self.0
            }

            /// Load every fixture; see [`Fixtures::load`].
            pub fn load(
                &self,
            ) -> $crate::exec::Run<
                impl ::core::future::IntoFuture<
                    Output = $crate::error::Result<usize>,
                    IntoFuture = impl ::core::future::Future<Output = $crate::error::Result<usize>> + Send + '_,
                > + '_,
                $crate::exec::PrimaryOnly,
            > {
                self.0.load()
            }

            $(
                /// The labelled row of this table.
                pub fn $method<'a>(
                    &'a self,
                    label: &'a str,
                ) -> $crate::exec::Run<
                    impl ::core::future::IntoFuture<
                    Output = $crate::error::Result<<$model as $crate::model::Model>::OfFixture>,
                    IntoFuture = impl ::core::future::Future<Output = $crate::error::Result<<$model as $crate::model::Model>::OfFixture>> + Send + 'a,
                > + 'a,
                    $crate::exec::AnyExec,
                > {
                    self.0.get::<<$model as $crate::model::Model>::OfFixture>(label)
                }
            )+
        }
    };
}

/// `Fixtures Load`: the name Rails gives a fixture set's batch.
static BATCH_LABEL: crate::ast::Label = crate::ast::Label {
    model: "Fixtures",
    kind: crate::ast::StatementKind::Load,
    retryable: false,
};

fn plain(sql: &str) -> Statement {
    Statement::new(sql.to_string(), Vec::new())
}

/// The part of a path that names a fixture set.
fn file_name(part: Option<&std::ffi::OsStr>) -> String {
    part.unwrap_or_default().to_string_lossy().into_owned()
}

fn collect_yml(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            collect_yml(&path, out)?;
        } else if path.extension().is_some_and(|e| e == "yml") {
            out.push(path);
        }
    }
    Ok(())
}

fn parse(
    table: &str,
    yaml: &str,
    path: Option<&std::path::Path>,
) -> Result<(Vec<Row>, Option<String>)> {
    let bad = |message: String| Error::Configuration(format!("fixtures {table}: {message}"));
    if yaml.trim().is_empty() {
        return Ok((Vec::new(), None));
    }
    let doc = parse_merged(table, yaml)?;
    let Some(map) = fixture_map(table, doc, path)? else {
        return Ok((Vec::new(), None));
    };
    if let Some(p) = path {
        check_row_bodies(&map, p)?;
    }
    let mut rows = Vec::new();
    let mut model_class = None;
    let mut ignore: Vec<String> = Vec::new();
    for (label, body) in map {
        let label = scalar_text(&label).ok_or_else(|| bad("a label must be a scalar".into()))?;
        let Yaml::Mapping(body) = body else {
            if label == "_fixture" {
                return Err(bad(format!(
                    "Invalid `_fixture` section: `_fixture` must be a hash{}",
                    at_path(path)
                )));
            }
            return Err(bad(format!("`{label}` must be a map of column to value")));
        };
        let values = row_values(table, &label, body)?;
        if label == "_fixture" {
            fixture_section(table, values, path, &mut model_class, &mut ignore)?;
        } else if label == "DEFAULTS" {
            // Rails: "any fixture labeled DEFAULTS is safely ignored". It is a YAML anchor to merge
            // with `<<: *DEFAULTS`, which `apply_merge` above resolves; it is not merged by itself.
        } else {
            rows.push(Row { label, values });
        }
    }
    rows.retain(|row| !ignore.contains(&row.label));
    Ok((rows, model_class))
}

/// The YAML document of [`parse`], its `<<` merge keys resolved.
fn parse_merged(table: &str, yaml: &str) -> Result<Yaml> {
    let bad = |message: String| Error::Configuration(format!("fixtures {table}: {message}"));
    let mut doc: Yaml =
        serde_yaml::from_str(yaml).map_err(|e| bad(format!("invalid YAML: {e}")))?;
    // `<<: *anchor` merge keys, as Psych resolves them.
    // A merged anchor may itself hold `<<` (`PUBLISHED_PAPERBACK` merges `PUBLISHED`), which one
    // pass leaves in the copy, so merge until none is left.
    for _ in 0..8 {
        doc.apply_merge()
            .map_err(|e| bad(format!("invalid YAML merge key: {e}")))?;
        if !has_merge_key(&doc) {
            break;
        }
    }
    Ok(doc)
}

/// The label-to-row map of a parsed fixture document; `None` for an empty (null) document.
fn fixture_map(
    table: &str,
    doc: Yaml,
    path: Option<&std::path::Path>,
) -> Result<Option<serde_yaml::Mapping>> {
    let bad = |message: String| Error::Configuration(format!("fixtures {table}: {message}"));
    let map = match doc {
        Yaml::Null => return Ok(None),
        Yaml::Mapping(map) => map,
        // `--- !omap` is an ordered map: a list of one-entry maps, read in order.
        Yaml::Tagged(tagged) if tagged.tag == "!omap" || tagged.tag == "omap" => {
            let Yaml::Sequence(entries) = tagged.value else {
                return Err(bad("`!omap` must be a list of one-entry maps".into()));
            };
            let mut merged = serde_yaml::Mapping::new();
            for entry in entries {
                let Yaml::Mapping(one) = entry else {
                    return Err(bad("`!omap` must be a list of one-entry maps".into()));
                };
                for (k, v) in one {
                    merged.insert(k, v);
                }
            }
            merged
        }
        _ => {
            return Err(match path {
                Some(p) => Error::Configuration(format!("fixture is not a hash: {}", p.display())),
                None => bad("the file must be a map of label to row".into()),
            })
        }
    };
    Ok(Some(map))
}

/// A fixture file's labels whose body is not a map, named in one error.
fn check_row_bodies(map: &serde_yaml::Mapping, p: &std::path::Path) -> Result<()> {
    // Rails names every label whose body is not a map, in one error.
    let invalid: Vec<String> = map
        .iter()
        .filter(|(label, body)| {
            !matches!(body, Yaml::Mapping(_)) && scalar_text(label).as_deref() != Some("_fixture")
        })
        .filter_map(|(label, _)| scalar_text(label))
        .map(|l| format!("{l:?}"))
        .collect();
    if !invalid.is_empty() {
        return Err(Error::Configuration(format!(
            "fixture key is not a hash: {}, keys: [{}]",
            p.display(),
            invalid.join(", ")
        )));
    }
    Ok(())
}

/// The column values of the row `label`, its keys read as column names.
fn row_values(table: &str, label: &str, body: serde_yaml::Mapping) -> Result<Values> {
    let bad = |message: String| Error::Configuration(format!("fixtures {table}: {message}"));
    let mut values = Values::default();
    for (key, value) in body {
        let key = scalar_text(&key)
            .ok_or_else(|| bad(format!("`{label}`: a column name must be a scalar")))?;
        // `:name:` is a Ruby symbol key, which Rails reads as the column `name`.
        let key = key
            .strip_prefix(':')
            .filter(|rest| !rest.is_empty())
            .map_or_else(|| key.clone(), str::to_string);
        values.insert(key, value);
    }
    Ok(values)
}

/// A file's `_fixture:` section, read into `model_class` and `ignore`.
fn fixture_section(
    table: &str,
    values: Values,
    path: Option<&std::path::Path>,
    model_class: &mut Option<String>,
    ignore: &mut Vec<String>,
) -> Result<()> {
    let bad = |message: String| Error::Configuration(format!("fixtures {table}: {message}"));
    // Rails' `_fixture:` block: `model_class` names the model, `ignore` lists labels
    // that are only YAML anchors and are not rows.
    for (key, value) in values {
        match key.as_str() {
            "model_class" => {
                *model_class = Some(
                    scalar_text(&value)
                        .ok_or_else(|| bad("`_fixture: model_class` must be a name".into()))?,
                );
            }
            "ignore" => {
                // Rails: `ignore: base` or `ignore: [base, other]`.
                match &value {
                    Yaml::Sequence(list) => ignore.extend(list.iter().filter_map(scalar_text)),
                    one => ignore.extend(scalar_text(one)),
                }
            }
            other => {
                // Rails' `assert_valid_keys`.
                return Err(bad(format!(
                    "Invalid `_fixture` section: Unknown key: {other:?}. Valid keys are: \
                     \"model_class\", \"ignore\"{}",
                    at_path(path)
                )));
            }
        }
    }
    Ok(())
}

/// Whether any mapping in `doc` still has a `<<` merge key.
fn has_merge_key(doc: &Yaml) -> bool {
    match doc {
        Yaml::Mapping(map) => map
            .iter()
            .any(|(k, v)| k.as_str() == Some("<<") || has_merge_key(v)),
        Yaml::Sequence(items) => items.iter().any(has_merge_key),
        Yaml::Tagged(t) => has_merge_key(&t.value),
        _ => false,
    }
}

/// `: <path>` as Rails ends a fixture-file error, nothing for YAML given as text.
fn at_path(path: Option<&std::path::Path>) -> String {
    path.map(|p| format!(": {}", p.display()))
        .unwrap_or_default()
}

fn scalar_text(value: &Yaml) -> Option<String> {
    match value {
        Yaml::String(s) => Some(s.clone()),
        Yaml::Number(n) => Some(n.to_string()),
        Yaml::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

impl JoinSet {
    /// One `INSERT` for the row; `stamps` are the timestamp columns the table has.
    fn insert(
        &self,
        row: &Row,
        dialect: Dialect,
        now: Timestamp,
        stamps: &[String],
    ) -> Result<Statement> {
        let at = |detail: String| {
            Error::Configuration(format!("fixtures {} `{}`: {detail}", self.table, row.label))
        };
        let mut names: Vec<String> = Vec::new();
        let mut binds: Vec<Bind> = Vec::new();
        for (key, value) in &row.values {
            if let Some((_, column)) = self.refs.iter().find(|(name, _)| name == key) {
                let label =
                    scalar_text(value).ok_or_else(|| at(format!("`{key}` must be a label")))?;
                names.push((*column).to_string());
                binds.push(Bind::I64(identify(&label)));
                continue;
            }
            let bind = match value {
                Yaml::Null => Bind::Null(LogicalType::Text),
                Yaml::Bool(b) => Bind::Bool(*b),
                Yaml::Number(n) => match (n.as_i64(), n.as_f64()) {
                    (Some(i), _) => Bind::I64(i),
                    (None, Some(f)) => Bind::F64(f),
                    _ => return Err(at(format!("`{key}`: unreadable number"))),
                },
                Yaml::String(s) => Bind::Text(s.clone()),
                _ => return Err(at(format!("`{key}` must be a scalar"))),
            };
            names.push(key.clone());
            binds.push(bind);
        }
        for column in stamps {
            if !names.contains(column) {
                names.push(column.clone());
                binds.push(Bind::Timestamp(now));
            }
        }
        let cols = ident_list(&names);
        let mut marks = Vec::with_capacity(binds.len());
        let mut sent = Vec::with_capacity(binds.len());
        for bind in binds {
            // As in `render_insert`.
            if matches!(bind, Bind::Null(_)) {
                marks.push("NULL".to_owned());
                continue;
            }
            sent.push(bind);
            marks.push(match dialect {
                Dialect::Postgres => format!("${}", sent.len()),
                Dialect::Sqlite => "?".to_owned(),
            });
        }
        let marks = marks.join(", ");
        let sql = format!(
            "INSERT INTO {} ({cols}) VALUES ({marks})",
            ident(self.table)
        );
        Ok(Statement::new(sql, sent))
    }
}

impl TableSet {
    /// Rails' `TableRow#initialize` on one row (see [`Fixtures::table_rows`]): the row as Rails
    /// leaves it, and the join rows its inline `habtm` lists add, with their join table.
    fn table_row(
        &self,
        row: &Row,
        now: Timestamp,
    ) -> Result<(FixtureRow, Vec<(&'static str, FixtureRow)>)> {
        let mut values = self.stamped_interpolated(row, now);
        // `generate_primary_key` / `generate_composite_primary_key`
        self.generate_keys(row, &mut values);
        // `resolve_enums`
        self.resolve_enum_names(&mut values);
        // `resolve_sti_reflections`: `belongs_to` labels, then `has_many :through` lists.
        self.resolve_morph_labels(row, &mut values)?;
        self.resolve_ref_labels(row, &mut values)?;
        let joins = self.habtm_join_rows(row, &mut values)?;
        let own = values
            .into_iter()
            .map(|(k, v)| {
                let v = json_of(&v);
                (k, v)
            })
            .collect();
        Ok((own, joins))
    }

    /// [`Self::table_row`]'s `fill_timestamps` and `interpolate_label` of the row's values.
    fn stamped_interpolated(&self, row: &Row, now: Timestamp) -> Values {
        let mut values = row.values.clone();
        // `fill_timestamps`
        if self.record_timestamps {
            for column in self.created.iter().chain(self.updated) {
                if !values.contains_key(column) {
                    values.insert(
                        (*column).to_string(),
                        Yaml::String(now.format("%Y-%m-%d %H:%M:%S%.6f").to_string()),
                    );
                }
            }
        }
        // `interpolate_label`
        let mut interpolated = Values::default();
        for (key, value) in values {
            let value = match value {
                Yaml::String(text) => Yaml::String(text.replace("$LABEL", &row.label)),
                other => other,
            };
            interpolated.insert(key, value);
        }
        interpolated
    }

    /// [`Self::table_row`]'s generated primary key values, for the key columns the row leaves out.
    fn generate_keys(&self, row: &Row, values: &mut Values) {
        let keys: Vec<&ColumnInfo> = self.columns.iter().filter(|c| c.primary_key).collect();
        let composite = composite_identify(&row.label, keys.len());
        for (position, key) in keys.iter().enumerate() {
            if values.contains_key(key.name) {
                continue;
            }
            let id = if key.logical == LogicalType::Uuid && keys.len() == 1 {
                Yaml::String(identify_uuid(&row.label).to_string())
            } else if keys.len() > 1 {
                Yaml::Number(composite[position].into())
            } else {
                Yaml::Number(identify(&row.label).into())
            };
            values.insert(key.name.to_string(), id);
        }
    }

    /// [`Self::table_row`]'s enum names replaced by the values they store.
    fn resolve_enum_names(&self, values: &mut Values) {
        for (column, names) in &self.enums {
            let Some(text) = values.get(column).and_then(Yaml::as_str) else {
                continue;
            };
            let text = text.strip_prefix(':').unwrap_or(text);
            if let Some((_, stored)) = names.iter().find(|(n, _)| *n == text) {
                let stored = match stored {
                    EnumStored::Int(n) => Yaml::Number(i64::from(*n).into()),
                    EnumStored::Bool(b) => Yaml::Bool(*b),
                    EnumStored::Null => Yaml::Null,
                };
                values.insert((*column).to_string(), stored);
            }
        }
    }

    /// [`Self::table_row`]'s polymorphic `label (Type)` values replaced by their type and id columns.
    fn resolve_morph_labels(&self, row: &Row, values: &mut Values) -> Result<()> {
        let at = |detail: String| {
            Error::Configuration(format!("fixtures {} `{}`: {detail}", self.table, row.label))
        };
        for (key, type_column, id_column) in &self.morphs {
            let Some(value) = values.remove(key) else {
                continue;
            };
            let text =
                scalar_text(&value).ok_or_else(|| at(format!("`{key}` must be `label (Type)`")))?;
            let (label, kind) = text
                .trim()
                .strip_suffix(')')
                .and_then(|t| t.split_once('('))
                .map(|(l, k)| (l.trim().to_string(), k.trim().to_string()))
                .ok_or_else(|| at(format!("`{key}` must be `label (Type)`, got `{text}`")))?;
            values.insert((*type_column).to_string(), Yaml::String(kind));
            values.insert((*id_column).to_string(), self.id_yaml(id_column, &label));
        }
        Ok(())
    }

    /// [`Self::table_row`]'s `belongs_to` labels replaced by the keys they stand for.
    fn resolve_ref_labels(&self, row: &Row, values: &mut Values) -> Result<()> {
        let at = |detail: String| {
            Error::Configuration(format!("fixtures {} `{}`: {detail}", self.table, row.label))
        };
        for (key, columns) in &self.refs {
            let Some(value) = values.remove(key) else {
                continue;
            };
            let label =
                scalar_text(&value).ok_or_else(|| at(format!("`{key}` must be a label")))?;
            if let Some(custom) = self.custom_keys.iter().find(|c| c.key == *key) {
                return Err(Error::Configuration(custom.message(&row.label, &label)));
            }
            if let [one] = columns.as_slice() {
                values.insert((*one).to_string(), self.id_yaml(one, &label));
            } else {
                for (name, id) in columns
                    .iter()
                    .zip(composite_identify(&label, columns.len()))
                {
                    if !values.contains_key(name) {
                        values.insert((*name).to_string(), Yaml::Number(id.into()));
                    }
                }
            }
        }
        Ok(())
    }

    /// [`Self::table_row`]'s inline `habtm` lists, removed from `values` and made join rows.
    fn habtm_join_rows(
        &self,
        row: &Row,
        values: &mut Values,
    ) -> Result<Vec<(&'static str, FixtureRow)>> {
        let at = |detail: String| {
            Error::Configuration(format!("fixtures {} `{}`: {detail}", self.table, row.label))
        };
        let mut joins = Vec::new();
        for (key, join, owner_columns, target_column) in &self.habtm {
            let Some(value) = values.remove(key) else {
                continue;
            };
            let targets: Vec<String> = match &value {
                Yaml::Sequence(labels) => labels.iter().filter_map(scalar_text).collect(),
                Yaml::String(text) => text.split(',').map(|p| p.trim().to_string()).collect(),
                _ => return Err(at(format!("`{key}` must be a list of labels"))),
            };
            for target in targets {
                let mut join_row = vec![(
                    (*target_column).to_string(),
                    json_of(&Yaml::Number(identify(&target).into())),
                )];
                for (join_column, owner_column) in owner_columns {
                    let value = values
                        .get(owner_column)
                        .cloned()
                        .unwrap_or_else(|| Yaml::Number(identify(&row.label).into()));
                    join_row.push(((*join_column).to_string(), json_of(&value)));
                }
                joins.push((*join, join_row));
            }
        }
        Ok(joins)
    }

    /// The value the row was written with in its key column `column`: what the row gives, else the
    /// key the label generates ([`identify`], or the column's part of [`composite_identify`]).
    fn owner_bind(&self, row: &Row, column: &str) -> Result<Bind> {
        let keys: Vec<&ColumnInfo> = self.columns.iter().filter(|c| c.primary_key).collect();
        let info = self.columns.iter().find(|c| c.name == column);
        if let (Some(info), Some(value)) = (info, row.values.get(column)) {
            return bind_of(info, value).map_err(Error::Configuration);
        }
        if keys.len() > 1
            && let Some(position) = keys.iter().position(|c| c.name == column)
        {
            return Ok(Bind::I64(
                composite_identify(&row.label, keys.len())[position],
            ));
        }
        Ok(self.id_bind(column, &row.label))
    }

    /// The YAML value a label stands for in `column` (see [`id_bind`](Self::id_bind)).
    fn id_yaml(&self, column: &str, label: &str) -> Yaml {
        match self.columns.iter().find(|c| c.name == column) {
            Some(c) if c.logical == LogicalType::Uuid => {
                Yaml::String(identify_uuid(label).to_string())
            }
            _ => Yaml::Number(identify(label).into()),
        }
    }

    /// Rails' `table "parrots" has no columns named "arrr", "foobar".`: every key of every row
    /// that is neither a column nor a name the set resolves (a reference, a polymorphic
    /// reference, an inline `habtm` list), in the order met, in one error.
    fn check_columns(&self) -> Result<()> {
        let mut unknown: Vec<&str> = Vec::new();
        for row in &self.rows {
            for key in row.values.keys() {
                let known = self.columns.iter().any(|c| c.name == key)
                    || self.habtm.iter().any(|(name, ..)| name == key)
                    || self.morphs.iter().any(|(name, ..)| name == key)
                    || self.refs.iter().any(|(name, _)| name == key);
                if !known && !unknown.contains(&key.as_str()) {
                    unknown.push(key);
                }
            }
        }
        if unknown.is_empty() {
            return Ok(());
        }
        let names = unknown
            .iter()
            .map(|n| format!("{n:?}"))
            .collect::<Vec<_>>()
            .join(", ");
        Err(Error::Configuration(format!(
            "table \"{}\" has no columns named {names}.",
            self.table
        )))
    }

    /// The key a label stands for in `column`: `identify(label)`, or its uuid for a uuid column.
    fn id_bind(&self, column: &str, label: &str) -> Bind {
        match self.columns.iter().find(|c| c.name == column) {
            Some(c) if c.logical == LogicalType::Uuid => Bind::Uuid(identify_uuid(label)),
            _ => Bind::I64(identify(label)),
        }
    }

    /// The join rows of the row's `habtm` keys.
    fn joins(
        &self,
        row: &Row,
        dialect: Dialect,
        now: Timestamp,
        stamps: &BTreeMap<&str, Vec<String>>,
    ) -> Result<Vec<Statement>> {
        let mut out = Vec::new();
        for (key, join, owner, target) in &self.habtm {
            // The owner's key is the one the row was written with: its own `id:` when it gave
            // one (Rails `join[lhs_key] = @row[pk]`, each column of a composite key).
            let owner_binds = owner
                .iter()
                .map(|(_, column)| self.owner_bind(row, column))
                .collect::<Result<Vec<Bind>>>()?;
            let Some(value) = row.values.get(key) else {
                continue;
            };
            // Rails (`table_row.rb:194`): a list, or a string split on commas.
            let split: Vec<Yaml>;
            let labels = match value {
                Yaml::Sequence(labels) => labels,
                Yaml::String(text) => {
                    split = text
                        .split(',')
                        .map(|part| Yaml::String(part.trim().to_string()))
                        .collect();
                    &split
                }
                _ => {
                    return Err(Error::Configuration(format!(
                        "fixtures {} `{}`: `{key}` must be a list of labels",
                        self.table, row.label
                    )));
                }
            };
            for label in labels {
                let label = scalar_text(label).ok_or_else(|| {
                    Error::Configuration(format!(
                        "fixtures {} `{}`: `{key}` must be a list of labels",
                        self.table, row.label
                    ))
                })?;
                // Timestamp columns the join table happens to have are filled, as Rails does.
                let extra = stamps.get(join).map(Vec::as_slice).unwrap_or_default();
                let mut names = String::new();
                for (column, _) in owner {
                    let _ = write!(names, "{}, ", ident(column));
                }
                let _ = write!(names, "{}", ident(target));
                let mut binds = owner_binds.clone();
                binds.push(Bind::I64(identify(&label)));
                for column in extra {
                    let _ = write!(names, ", {}", ident(column));
                    binds.push(Bind::Timestamp(now));
                }
                let marks = (1..=binds.len())
                    .map(|n| match dialect {
                        Dialect::Postgres => format!("${n}"),
                        _ => "?".to_string(),
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                let sql = format!("INSERT INTO {} ({names}) VALUES ({marks})", ident(join));
                out.push(Statement::new(sql, binds));
            }
        }
        Ok(out)
    }

    #[allow(clippy::expect_used, reason = "the names were listed from `given`")]
    fn insert(&self, row: &Row, now: Timestamp) -> Result<Insert> {
        let mut given: BTreeMap<&str, Bind> = BTreeMap::new();
        for (key, value) in &row.values {
            if self.habtm.iter().any(|(name, ..)| name == key) {
                continue;
            }
            if let Some((_, type_column, id_column)) =
                self.morphs.iter().find(|(name, ..)| name == key)
            {
                self.give_morph(row, key, value, (*type_column, *id_column), &mut given)?;
                continue;
            }
            if let Some((_, column)) = self.refs.iter().find(|(name, _)| name == key) {
                self.give_ref(row, key, value, column, &mut given)?;
                continue;
            }
            self.give_column(row, key, value, &mut given)?;
        }
        self.give_generated(row, now, &mut given);
        let names: Vec<&'static str> = self
            .columns
            .iter()
            .map(|c| c.name)
            .filter(|n| given.contains_key(n))
            .collect();
        // reason: the names were listed from `given`
        let binds = names
            .iter()
            .map(|name| given.remove(name).expect("listed from `given`"))
            .collect();
        Ok(Insert {
            table: self.table.to_string(),
            names: names.into_iter().map(str::to_string).collect(),
            binds,
        })
    }

    /// [`Self::insert`]'s polymorphic `label (Type)` value `value` of `key`: its id and type columns.
    fn give_morph(
        &self,
        row: &Row,
        key: &str,
        value: &Yaml,
        (type_column, id_column): (&'static str, &'static str),
        given: &mut BTreeMap<&'static str, Bind>,
    ) -> Result<()> {
        let at = |detail: String| {
            Error::Configuration(format!("fixtures {} `{}`: {detail}", self.table, row.label))
        };
        let text =
            scalar_text(value).ok_or_else(|| at(format!("`{key}` must be `label (Type)`")))?;
        let (label, kind) = text
            .trim()
            .strip_suffix(')')
            .and_then(|t| t.split_once('('))
            .map(|(l, k)| (l.trim(), k.trim()))
            .filter(|(l, k)| !l.is_empty() && !k.is_empty())
            .ok_or_else(|| at(format!("`{key}` must be `label (Type)`, got `{text}`")))?;
        given.insert(id_column, self.id_bind(id_column, label));
        given.insert(type_column, Bind::Text(kind.to_string()));
        Ok(())
    }

    /// [`Self::insert`]'s `belongs_to` label `value` of `key`: the key column(s) `column` it fills.
    fn give_ref(
        &self,
        row: &Row,
        key: &str,
        value: &Yaml,
        column: &[&'static str],
        given: &mut BTreeMap<&'static str, Bind>,
    ) -> Result<()> {
        let at = |detail: String| {
            Error::Configuration(format!("fixtures {} `{}`: {detail}", self.table, row.label))
        };
        let label = scalar_text(value).ok_or_else(|| at(format!("`{key}` must be a label")))?;
        if let Some(custom) = self.custom_keys.iter().find(|c| c.key == key) {
            // Rails' `PrimaryKeyError` message is not prefixed with the table and label.
            return Err(Error::Configuration(custom.message(&row.label, &label)));
        }
        if let [one] = column {
            given.insert(one, self.id_bind(one, &label));
        } else {
            // A composite key: Rails' `composite_identify`, one value per key column.
            // Rails (`table_row.rb`): a column the row already gives is not replaced.
            for (name, id) in column.iter().zip(composite_identify(&label, column.len())) {
                if !row.values.contains_key(name) {
                    given.insert(name, Bind::I64(id));
                }
            }
        }
        Ok(())
    }

    /// [`Self::insert`]'s plain column `key`: `value` interpolated, its enum name resolved, encrypted
    /// or bound by type.
    fn give_column(
        &self,
        row: &Row,
        key: &str,
        value: &Yaml,
        given: &mut BTreeMap<&'static str, Bind>,
    ) -> Result<()> {
        let at = |detail: String| {
            Error::Configuration(format!("fixtures {} `{}`: {detail}", self.table, row.label))
        };
        let column = self
            .columns
            .iter()
            .find(|c| c.name == key)
            .ok_or_else(|| at(format!("`{key}` is not a column of {}", self.model)))?;
        let mut value = interpolate(value, &row.label).map_err(at)?;
        if let (Some((_, names)), Some(text)) = (
            self.enums.iter().find(|(c, _)| *c == column.name),
            value.as_str(),
        ) {
            {
                // `status: :published` is a Ruby Symbol in Psych: the name without its colon.
                let text = text.strip_prefix(':').unwrap_or(text);
                let stored = names.iter().find(|(n, _)| *n == text).ok_or_else(|| {
                    at(format!(
                        "`{}`: `{text}` is not one of {}",
                        column.name,
                        names.iter().map(|(n, _)| *n).collect::<Vec<_>>().join(", ")
                    ))
                })?;
                value = match stored.1 {
                    EnumStored::Int(n) => Yaml::Number(i64::from(n).into()),
                    EnumStored::Bool(b) => Yaml::Bool(b),
                    EnumStored::Null => Yaml::Null,
                };
            }
        }
        let bind =
            if let Some((_, encrypt)) = self.encrypted.iter().find(|(c, _)| *c == column.name) {
                match &value {
                    Yaml::Null => Bind::Null(LogicalType::Text),
                    Yaml::Mapping(_) | Yaml::Sequence(_) => encrypt(
                        &serde_json::to_string(&value)
                            .map_err(|e| at(format!("`{}`: {e}", column.name)))?,
                    ),
                    other => encrypt(&scalar_text(other).ok_or_else(|| {
                        at(format!("`{}`: expected a value to encrypt", column.name))
                    })?),
                }
            } else {
                bind_of(column, &value).map_err(|e| at(format!("`{}`: {e}", column.name)))?
            };
        given.insert(column.name, bind);
        Ok(())
    }

    /// [`Self::insert`]'s generated values: the primary key from the label, and the timestamps.
    fn give_generated(&self, row: &Row, now: Timestamp, given: &mut BTreeMap<&'static str, Bind>) {
        let pk_width = self.columns.iter().filter(|c| c.primary_key).count();
        let composite = composite_identify(&row.label, pk_width);
        let mut pk_position = 0usize;
        for column in self.columns {
            let position = if column.primary_key {
                pk_position += 1;
                pk_position - 1
            } else {
                0
            };
            if given.contains_key(column.name) {
                continue;
            }
            if column.primary_key && column.logical == LogicalType::Uuid && pk_width == 1 {
                given.insert(column.name, Bind::Uuid(identify_uuid(&row.label)));
            } else if (column.logical == LogicalType::Integer
                || column.logical == LogicalType::BigInt)
                && column.primary_key
            {
                let value = if pk_width > 1 {
                    composite[position]
                } else {
                    identify(&row.label)
                };
                given.insert(column.name, Bind::I64(value));
            } else if self.record_timestamps
                && (self.created.contains(&column.name) || self.updated.contains(&column.name))
            {
                given.insert(column.name, Bind::Timestamp(now));
            }
        }
    }
}

/// Rails' `connection.insert_fixtures_set(fixture_set, tables_to_delete)`: write rows as they are,
/// with no labels, keys or timestamps generated (a key the rows leave out is the table's own,
/// `AUTOINCREMENT` / a sequence). In one transaction (a savepoint of an open one), so that a failed
/// insert puts the deleted rows back, and with referential integrity off: delete every row of
/// `tables_to_delete`, then write each table's rows, one multi-row `INSERT` per run of rows that
/// fill the same columns. A list or map value is written as its YAML (Rails' `with_yaml_fallback`).
/// Table and column names are quoted, each as one name.
///
/// # Errors
/// A database error, or [`Error::Configuration`] for a value that cannot be written.
pub async fn insert_fixtures_set<E: Primary>(
    db: &E,
    fixture_set: &[(&str, Vec<FixtureRow>)],
    tables_to_delete: &[&str],
) -> Result<()> {
    let mut inserts = Vec::new();
    for (table, rows) in fixture_set {
        for row in rows {
            let mut names = Vec::with_capacity(row.len());
            let mut binds = Vec::with_capacity(row.len());
            for (name, value) in row {
                names.push(name.clone());
                binds.push(json_bind(value).map_err(|e| {
                    Error::Configuration(format!("fixtures {table}: `{name}`: {e}"))
                })?);
            }
            inserts.push(Insert {
                table: (*table).to_string(),
                names,
                binds,
            });
        }
    }
    let inserts = group_inserts(inserts, Chunking::default(), db.dialect());
    atomically(Erased::new(db), async |tx| {
        let db = Erased::new(tx);
        disable_referential_integrity(db).await?;
        for table in tables_to_delete {
            db.__execute(plain(&format!("DELETE FROM {}", ident(table))))
                .await?;
        }
        for statement in inserts {
            db.__execute(statement).await?;
        }
        restore_referential_integrity(db).await
    })
    .await
}

/// A JSON fixture value as a bind: its scalar, or the YAML text of a list or map.
fn json_bind(value: &serde_json::Value) -> std::result::Result<Bind, String> {
    use serde_json::Value as J;
    Ok(match value {
        J::Null => Bind::Null(LogicalType::Text),
        J::Bool(b) => Bind::Bool(*b),
        J::Number(n) => match (n.as_i64(), n.as_f64()) {
            (Some(i), _) => Bind::I64(i),
            (None, Some(f)) => Bind::F64(f),
            _ => return Err(format!("unreadable number {n}")),
        },
        J::String(s) => Bind::Text(s.clone()),
        J::Array(_) | J::Object(_) => Bind::Text(yaml_dump(
            &serde_yaml::to_value(value).map_err(|e| e.to_string())?,
        )?),
    })
}

/// One row of [`Fixtures::table_rows`]: `(column, value)` in Rails' key order.
pub type FixtureRow = Vec<(String, serde_json::Value)>;

/// A YAML value as JSON: scalars as themselves, a `!binary` value as its base64 text, a tagged
/// value as its inner value.
fn json_of(value: &Yaml) -> serde_json::Value {
    match value {
        Yaml::Null => serde_json::Value::Null,
        Yaml::Bool(b) => serde_json::Value::Bool(*b),
        Yaml::Number(n) => n
            .as_i64()
            .map(serde_json::Value::from)
            .or_else(|| n.as_f64().map(serde_json::Value::from))
            .unwrap_or(serde_json::Value::Null),
        Yaml::String(s) => serde_json::Value::String(s.clone()),
        Yaml::Sequence(items) => serde_json::Value::Array(items.iter().map(json_of).collect()),
        Yaml::Mapping(map) => serde_json::Value::Object(
            map.iter()
                .filter_map(|(k, v)| Some((scalar_text(k)?, json_of(v))))
                .collect(),
        ),
        Yaml::Tagged(tagged) => json_of(&tagged.value),
    }
}

/// One fixture row, ready to write.
struct Insert {
    table: String,
    names: Vec<String>,
    binds: Vec<Bind>,
}

/// How [`Fixtures::load`] groups rows into `INSERT` statements.
///
/// Consecutive rows of one table that fill the same columns share a multi-row `INSERT`, as
/// Rails' `insert_fixtures_set` writes one bulk `INSERT` per table. A statement stops growing at
/// the first limit reached (Rails splits a bulk insert at the adapter's `insert_all` /
/// `max_allowed_packet` size), and always before it would carry more than 32766 binds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Chunking {
    /// Most rows in one statement (`None`: no row limit).
    pub max_rows: Option<usize>,
    /// Most bytes of SQL text plus text/bytes values in one statement (an estimate).
    pub max_bytes: Option<usize>,
}

const fn bind_size(bind: &Bind) -> usize {
    match bind {
        Bind::Text(t) => t.len(),
        _ => 8,
    }
}

fn render_insert(rows: &[Insert], dialect: Dialect) -> Statement {
    let first = &rows[0];
    let mut sql = format!(
        "INSERT INTO {} ({}) VALUES ",
        ident(&first.table),
        ident_list(&first.names)
    );
    let mut binds = Vec::with_capacity(first.names.len() * rows.len());
    for (r, row) in rows.iter().enumerate() {
        if r > 0 {
            sql.push_str(", ");
        }
        sql.push('(');
        for (i, bind) in row.binds.iter().enumerate() {
            if i > 0 {
                sql.push_str(", ");
            }
            // Written out: a parameter needs the type of its column, which is not known here.
            if matches!(bind, Bind::Null(_)) {
                sql.push_str("NULL");
                continue;
            }
            match dialect {
                Dialect::Sqlite => sql.push('?'),
                Dialect::Postgres => {
                    let _ = write!(sql, "${}", binds.len() + 1);
                }
            }
            binds.push(bind.clone());
        }
        sql.push(')');
    }
    Statement::new(sql, binds)
}

/// Group consecutive same-table, same-column rows into statements within `chunking`.
/// Most bind parameters one fixture `INSERT` carries: SQLite's default
/// `SQLITE_MAX_VARIABLE_NUMBER` (PostgreSQL allows 65535).
const MAX_BINDS: usize = 32_766;

/// After a load: every foreign key of the loaded tables `mine` must find its row (Rails'
/// `check_all_foreign_keys_valid!` under `verify_foreign_keys_for_fixtures`), or this is the
/// `RuntimeError` Rails raises, an [`Error::Configuration`] reading "Foreign key violations
/// found in your fixture data. Ensure you aren't referring to labels that don't exist on
/// associations. Error from database:" and then the database's finding, which names the table.
async fn check_foreign_keys(db: Erased<'_>, mine: &[&str]) -> Result<()> {
    if db.dialect() == Dialect::Postgres {
        return check_postgres_foreign_keys(db, mine).await;
    }
    // Rails' SQLite adapter: "Foreign key violations found: <tables>".
    let rows = db.__fetch(plain("PRAGMA foreign_key_check")).await?;
    let mut tables: Vec<String> = Vec::new();
    for row in &rows {
        let table = row.get_string(0)?.unwrap_or_default();
        if mine.contains(&table.as_str()) && !tables.contains(&table) {
            tables.push(table);
        }
    }
    if tables.is_empty() {
        return Ok(());
    }
    Err(fk_violation(&format!(
        "Foreign key violations found: {}",
        tables.join(", ")
    )))
}

/// The error of [`check_foreign_keys`] for the database's finding `detail`.
fn fk_violation(detail: &str) -> Error {
    Error::Configuration(format!(
        "Foreign key violations found in your fixture data. Ensure you aren't referring \
         to labels that don't exist on associations. Error from database:\n\n{detail}"
    ))
}

/// The PostgreSQL branch of [`check_foreign_keys`]: each foreign key of a table in
/// `mine` counted for rows that reference a missing row.
async fn check_postgres_foreign_keys(db: Erased<'_>, mine: &[&str]) -> Result<()> {
    let keys = db
        .__fetch(plain(
            "SELECT con.conrelid::regclass::text, con.conname, con.confrelid::regclass::text, \
             (SELECT array_agg(quote_ident(a.attname) ORDER BY k.ord) \
                FROM unnest(con.conkey) WITH ORDINALITY k(num, ord) \
                JOIN pg_attribute a ON a.attrelid = con.conrelid AND a.attnum = k.num), \
             (SELECT array_agg(quote_ident(a.attname) ORDER BY k.ord) \
                FROM unnest(con.confkey) WITH ORDINALITY k(num, ord) \
                JOIN pg_attribute a ON a.attrelid = con.confrelid AND a.attnum = k.num), \
             c.relname \
             FROM pg_constraint con JOIN pg_class c ON c.oid = con.conrelid \
             WHERE con.contype = 'f' AND c.relnamespace = current_schema()::regnamespace",
        ))
        .await?;
    for key in &keys {
        let Some(check) = PgForeignKeyCheck::of(key, mine)? else {
            continue;
        };
        let rows = db.__fetch(plain(&check.sql)).await?;
        let bad = rows
            .first()
            .map_or(Ok(None), |r| r.get_i64(0))?
            .unwrap_or(0);
        if bad > 0 {
            let PgForeignKeyCheck { bare, name, to, .. } = check;
            return Err(fk_violation(&format!(
                "insert or update on table \"{bare}\" violates foreign key \
                 constraint \"{name}\": {bad} row(s) reference missing rows of {to}"
            )));
        }
    }
    Ok(())
}

/// One PostgreSQL foreign key of a fixture table and the query counting its dangling rows.
struct PgForeignKeyCheck {
    /// The count query.
    sql: String,
    /// The child table, unqualified.
    bare: String,
    /// The constraint's name.
    name: String,
    /// The parent table.
    to: String,
}

impl PgForeignKeyCheck {
    /// The check of one `pg_constraint` row; `None` when a field is NULL or the table is not in `mine`.
    fn of(key: &crate::driver::Row, mine: &[&str]) -> Result<Option<Self>> {
        let (Some(from), Some(name), Some(to)) =
            (key.get_string(0)?, key.get_string(1)?, key.get_string(2)?)
        else {
            return Ok(None);
        };
        let (Some(child), Some(parent), Some(bare)) = (
            key.get_array_string(3)?,
            key.get_array_string(4)?,
            key.get_string(5)?,
        ) else {
            return Ok(None);
        };
        if !mine.contains(&bare.as_str()) {
            return Ok(None);
        }
        let join = child
            .iter()
            .zip(&parent)
            .map(|(c, p)| format!("p.{p} = c.{c}"))
            .collect::<Vec<_>>()
            .join(" AND ");
        let present = child
            .iter()
            .map(|c| format!("c.{c} IS NOT NULL"))
            .collect::<Vec<_>>()
            .join(" AND ");
        let sql = format!(
            "SELECT COUNT(*) FROM {from} c WHERE {present} AND NOT EXISTS \
             (SELECT 1 FROM {to} p WHERE {join})"
        );
        Ok(Some(Self {
            sql,
            bare,
            name,
            to,
        }))
    }
}

/// The PostgreSQL batching step of [`Fixtures::load`]: more than one statement becomes one
/// multi-statement query when every one inlines; otherwise `statements` comes back as given.
fn batch_for_postgres(mut statements: Vec<Statement>, dialect: Dialect) -> Vec<Statement> {
    // PostgreSQL: Rails' `insert_fixtures_set` sends every `INSERT` as one multi-statement
    // query (`execute_batch`, joined by `;\n`), so a set loads in one round trip and fails as a
    // whole. The values are written into the text then, as Rails writes them.
    if dialect == Dialect::Postgres && statements.len() > 1 {
        let inlined: Option<Vec<String>> = statements
            .iter()
            .map(|s| crate::render::inline_binds(&s.sql, &s.binds, Dialect::Postgres).ok())
            .collect();
        if let Some(texts) = inlined {
            let mut batch = plain(&texts.join(";\n"));
            batch.label = Some(&BATCH_LABEL);
            statements = vec![batch];
        }
    }
    statements
}

fn group_inserts(rows: Vec<Insert>, chunking: Chunking, dialect: Dialect) -> Vec<Statement> {
    let mut out = Vec::new();
    let mut batch: Vec<Insert> = Vec::new();
    let mut size = 0usize;
    for row in rows {
        let cost = row.names.len() * 8 + row.binds.iter().map(bind_size).sum::<usize>();
        let fits = batch.first().is_none_or(|first| {
            first.table == row.table
                && first.names == row.names
                && (batch.len() + 1) * row.binds.len() <= MAX_BINDS
                && chunking.max_rows.is_none_or(|m| batch.len() < m.max(1))
                && chunking.max_bytes.is_none_or(|m| size + cost <= m)
        });
        if !fits {
            out.push(render_insert(&batch, dialect));
            batch.clear();
            size = 0;
        }
        size += cost;
        batch.push(row);
    }
    if !batch.is_empty() {
        out.push(render_insert(&batch, dialect));
    }
    out
}

/// Replace each `<%= expression %>` with `hook(expression)`. `<% .. %>` without `=` is
/// refused: the pass has no control flow.
fn expand_template(
    table: &str,
    text: &str,
    hook: &dyn Fn(&str) -> Result<String>,
) -> Result<String> {
    let bad = |m: String| Error::Configuration(format!("fixtures {table}: {m}"));
    // Split into text and tags, then run the tags: `<%= expression %>` goes to a loop variable
    // or the hook; `<% (a..b).each do |v| %>` / `<% N.times do |v| %>` .. `<% end %>` repeat
    // their body (Rails ERB, the loop forms fixture files use).
    let mut parts: Vec<(bool, &str)> = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find("<%") {
        parts.push((false, &rest[..at]));
        let tag = &rest[at + 2..];
        let end = tag
            .find("%>")
            .ok_or_else(|| bad("an unclosed `<%` tag".into()))?;
        parts.push((true, &tag[..end]));
        rest = &tag[end + 2..];
    }
    parts.push((false, rest));
    let mut out = String::with_capacity(text.len());
    let mut vars: Vec<(String, i64)> = Vec::new();
    run_template(&parts, &mut 0, &mut vars, true, hook, &mut out).map_err(bad)?;
    Ok(out)
}

/// A loop header `(a..b).each do |v|` / `(a...b).each do |v|` / `N.times do |v|`: the variable
/// and the values it takes.
fn loop_header(code: &str, vars: &[(String, i64)]) -> Option<(String, Vec<i64>)> {
    let value = |s: &str| -> Option<i64> {
        let s = s.trim();
        s.parse()
            .ok()
            .or_else(|| vars.iter().rev().find(|(n, _)| n == s).map(|(_, v)| *v))
    };
    let (head, var) = code.rsplit_once("do")?;
    let var = var
        .trim()
        .strip_prefix('|')?
        .strip_suffix('|')?
        .trim()
        .to_string();
    let head = head.trim();
    if let Some(n) = head.strip_suffix(".times") {
        return Some((var, (0..value(n)?).collect()));
    }
    let range = head
        .strip_suffix(".each")?
        .trim()
        .strip_prefix('(')?
        .strip_suffix(')')?;
    let (a, b, exclusive) = range
        .split_once("...")
        .map(|(a, b)| (a, b, true))
        .or_else(|| range.split_once("..").map(|(a, b)| (a, b, false)))?;
    let (a, b) = (value(a)?, value(b)?);
    Some((
        var,
        if exclusive {
            (a..b).collect()
        } else {
            (a..=b).collect()
        },
    ))
}

/// `var`, `var + 1`, `var - 1`, `var * 2`, or an integer: the value of a loop expression.
fn loop_expr(expr: &str, vars: &[(String, i64)]) -> Option<i64> {
    let atom = |s: &str| -> Option<i64> {
        let s = s.trim();
        s.parse()
            .ok()
            .or_else(|| vars.iter().rev().find(|(n, _)| n == s).map(|(_, v)| *v))
    };
    if let Some(v) = atom(expr) {
        return Some(v);
    }
    for op in ['+', '-', '*'] {
        if let Some((a, b)) = expr.split_once(op) {
            let (a, b) = (atom(a)?, atom(b)?);
            return Some(match op {
                '+' => a + b,
                '-' => a - b,
                _ => a * b,
            });
        }
    }
    None
}

/// A double-quoted literal with `#{loop expression}` interpolations (`"Category #{i}"`).
fn loop_string(expr: &str, vars: &[(String, i64)]) -> Option<String> {
    let inner = expr.strip_prefix('"')?.strip_suffix('"')?;
    if inner.contains('"') {
        return None;
    }
    let mut out = String::new();
    let mut rest = inner;
    while let Some(at) = rest.find("#{") {
        out.push_str(&rest[..at]);
        let tail = &rest[at + 2..];
        let end = tail.find('}')?;
        out.push_str(&loop_expr(tail[..end].trim(), vars)?.to_string());
        rest = &tail[end + 1..];
    }
    out.push_str(rest);
    Some(out)
}

/// One `<%= expr %>` tag of [`run_template`]: a loop string, a loop expression, else the hook's text.
fn run_output(
    expr: &str,
    vars: &[(String, i64)],
    hook: &dyn Fn(&str) -> Result<String>,
    out: &mut String,
) -> std::result::Result<(), String> {
    if let Some(text) = loop_string(expr, vars) {
        out.push_str(&text);
    } else if let Some(n) = loop_expr(expr, vars) {
        out.push_str(&n.to_string());
    } else {
        out.push_str(&hook(expr).map_err(|e| e.to_string())?);
    }
    Ok(())
}

/// Run `parts[*at..]` until the matching `end` (or the end of the parts); `live` is false while
/// skipping the body of a loop that runs zero times.
fn run_template(
    parts: &[(bool, &str)],
    at: &mut usize,
    vars: &mut Vec<(String, i64)>,
    live: bool,
    hook: &dyn Fn(&str) -> Result<String>,
    out: &mut String,
) -> std::result::Result<(), String> {
    while *at < parts.len() {
        let (is_tag, body) = parts[*at];
        *at += 1;
        if !is_tag {
            if live {
                out.push_str(body);
            }
            continue;
        }
        if let Some(expr) = body.strip_prefix('=') {
            if live {
                run_output(expr.trim(), vars, hook, out)?;
            }
            continue;
        }
        let code = body.trim();
        if code == "end" {
            return Ok(());
        }
        let Some((var, values)) = loop_header(code, vars) else {
            return Err(format!(
                "`<% {code} %>` has no meaning here: only `<%= expression %>` and `(a..b).each do |v|` / `N.times do |v|` .. `<% end %>` are expanded"
            ));
        };
        let body_start = *at;
        if !live || values.is_empty() {
            run_template(parts, at, vars, false, hook, out)?;
        }
        for value in values.iter().filter(|_| live) {
            *at = body_start;
            vars.push((var.clone(), *value));
            let r = run_template(parts, at, vars, true, hook, out);
            vars.pop();
            r?;
        }
    }
    Ok(())
}

/// Standard base64 (padding optional, whitespace ignored), for `!binary` values. Rails' fixture ERB
/// helper `binary(path)` (`FixtureSet::RenderContext#binary`): the file's bytes as a YAML binary
/// scalar (Psych's `!binary` form; the YAML reader here resolves the core `!!binary` tag to a plain
/// string), for a template hook to return (`data: <%= binary(ASSETS_ROOT + "/flowers.jpg") %>`).
///
/// # Errors
/// [`Error::Configuration`] when the file cannot be read.
pub fn binary(path: impl AsRef<std::path::Path>) -> Result<String> {
    let path = path.as_ref();
    let bytes = std::fs::read(path).map_err(|e| {
        Error::Configuration(format!("fixtures: cannot read {}: {e}", path.display()))
    })?;
    Ok(format!("!binary \"{}\"", base64_encode(&bytes)))
}

/// Standard base64 with padding (Ruby's `Base64.strict_encode64`).
fn base64_encode(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |acc, (i, b)| acc | u32::from(*b) << (16 - 8 * i));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(char::from(ALPHABET[((n >> (18 - 6 * i)) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// A YAML `!binary` tag (as Psych writes it).
fn is_binary_tag(tag: &serde_yaml::value::Tag) -> bool {
    let text = tag.to_string();
    matches!(
        text.as_str(),
        "!binary" | "binary" | "!!binary" | "tag:yaml.org,2002:binary"
    )
}

#[allow(clippy::cast_possible_truncation, reason = "bounded by prior checks")]
fn base64_decode(text: &str) -> std::result::Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in text
        .bytes()
        .filter(|c| !c.is_ascii_whitespace() && *c != b'=')
    {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return Err(format!("`{}` is not base64", c as char)),
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Ok(out)
}

/// `$LABEL` replaced in a string; ERB tags refused.
fn interpolate(value: &Yaml, label: &str) -> std::result::Result<Yaml, String> {
    match value {
        Yaml::String(s) => {
            if s.contains("<%") {
                return Err("ERB is not supported in fixtures: use `$LABEL`".into());
            }
            Ok(Yaml::String(s.replace("$LABEL", label)))
        }
        other => Ok(other.clone()),
    }
}

fn bind_of(column: &ColumnInfo, value: &Yaml) -> std::result::Result<Bind, String> {
    if matches!(value, Yaml::Null) {
        // A NULL for a NOT NULL column goes to the database, which refuses it
        // (`NotNullViolation`, as Rails' `insert_fixtures_set` does).
        return Ok(Bind::Null(column.logical));
    }
    match column.logical {
        LogicalType::Bool | LogicalType::SmallInt | LogicalType::Integer | LogicalType::BigInt => {
            int_bind(column, value)
        }
        LogicalType::Real | LogicalType::Double | LogicalType::Decimal => float_bind(column, value),
        LogicalType::Text | LogicalType::Enum(_) | LogicalType::Bytes | LogicalType::Json => {
            text_bind(column, value)
        }
        LogicalType::Timestamp
        | LogicalType::NaiveDateTime
        | LogicalType::Date
        | LogicalType::Time => time_bind(column, value),
        LogicalType::Uuid | LogicalType::Pg(_) | LogicalType::Array(_) => other_bind(column, value),
    }
}

/// [`bind_of`] for the boolean and integer columns.
fn int_bind(column: &ColumnInfo, value: &Yaml) -> std::result::Result<Bind, String> {
    use LogicalType as L;
    let wrong = |what: &str| format!("expected {what}, got {value:?}");
    // Psych reads an unquoted `000` as the integer 0 (a YAML 1.1 octal); the YAML here keeps it
    // as text. Only all-zero text is read so: `012` is 10 unquoted and 12 quoted in Rails, and the
    // text cannot say which.
    let int = || {
        value
            .as_i64()
            .or_else(|| {
                value
                    .as_str()
                    .filter(|t| !t.is_empty() && t.bytes().all(|b| b == b'0'))
                    .map(|_| 0)
            })
            .ok_or_else(|| wrong("an integer"))
    };
    Ok(match column.logical {
        L::Bool => Bind::Bool(value.as_bool().ok_or_else(|| wrong("a boolean"))?),
        L::SmallInt => Bind::I16(i16::try_from(int()?).map_err(|e| e.to_string())?),
        L::Integer => Bind::I32(i32::try_from(int()?).map_err(|e| e.to_string())?),
        L::BigInt => Bind::I64(int()?),
        _ => return Err(wrong("a value of the column's type")),
    })
}

/// [`bind_of`] for the floating point and decimal columns.
#[allow(clippy::cast_possible_truncation, reason = "bounded by prior checks")]
fn float_bind(column: &ColumnInfo, value: &Yaml) -> std::result::Result<Bind, String> {
    use LogicalType as L;
    let wrong = |what: &str| format!("expected {what}, got {value:?}");
    Ok(match column.logical {
        L::Real => Bind::F32(value.as_f64().ok_or_else(|| wrong("a number"))? as f32),
        L::Double => Bind::F64(value.as_f64().ok_or_else(|| wrong("a number"))?),
        L::Decimal => Bind::Decimal(
            scalar_text(value)
                .ok_or_else(|| wrong("a decimal"))?
                .parse()
                .map_err(|e| format!("{e}"))?,
        ),
        _ => return Err(wrong("a value of the column's type")),
    })
}

/// [`bind_of`] for the text, enum, binary and JSON columns.
fn text_bind(column: &ColumnInfo, value: &Yaml) -> std::result::Result<Bind, String> {
    use LogicalType as L;
    let wrong = |what: &str| format!("expected {what}, got {value:?}");
    Ok(match column.logical {
        // Rails' `with_yaml_fallback`: a list or map in a text column is written as its YAML.
        L::Text => match value {
            Yaml::Sequence(_) | Yaml::Mapping(_) => Bind::Text(yaml_dump(value)?),
            _ => Bind::Text(scalar_text(value).ok_or_else(|| wrong("text"))?),
        },
        L::Enum(ty) => Bind::Enum(ty, scalar_text(value).ok_or_else(|| wrong("text"))?),
        L::Bytes => match value {
            // `!binary |` base64, as Rails' binary fixtures are written.
            Yaml::Tagged(t) if is_binary_tag(&t.tag) => Bind::Bytes(base64_decode(
                t.value.as_str().ok_or_else(|| wrong("base64 text"))?,
            )?),
            _ => Bind::Bytes(
                value
                    .as_str()
                    .ok_or_else(|| wrong("text or `!binary`"))?
                    .as_bytes()
                    .to_vec(),
            ),
        },
        L::Json => Bind::Json(serde_json::to_value(value).map_err(|e| e.to_string())?),
        _ => return Err(wrong("a value of the column's type")),
    })
}

/// [`bind_of`] for the date and time columns.
fn time_bind(column: &ColumnInfo, value: &Yaml) -> std::result::Result<Bind, String> {
    use LogicalType as L;
    let wrong = |what: &str| format!("expected {what}, got {value:?}");
    Ok(match column.logical {
        L::Timestamp => {
            let text = value.as_str().ok_or_else(|| wrong("a timestamp"))?;
            Bind::Timestamp(parse_timestamp(text)?)
        }
        L::NaiveDateTime => {
            let text = value.as_str().ok_or_else(|| wrong("a datetime"))?;
            Bind::NaiveDateTime(parse_timestamp(text)?.naive_utc())
        }
        L::Date => Bind::Date(
            value
                .as_str()
                .ok_or_else(|| wrong("a date"))?
                .parse()
                .map_err(|e| format!("{e}"))?,
        ),
        L::Time => {
            let text = value.as_str().ok_or_else(|| wrong("a time"))?;
            // Rails' Time type: a full date-time keeps its time of day in UTC
            // (`2005-01-30t15:28:00+01:00` is `14:28:00`).
            Bind::Time(match text.parse() {
                Ok(time) => time,
                Err(e) => parse_timestamp(text)
                    .map_err(|_| format!("{e}"))?
                    .naive_utc()
                    .time(),
            })
        }
        _ => return Err(wrong("a value of the column's type")),
    })
}

/// [`bind_of`] for the uuid, PostgreSQL-specific and array columns.
fn other_bind(column: &ColumnInfo, value: &Yaml) -> std::result::Result<Bind, String> {
    use LogicalType as L;
    let wrong = |what: &str| format!("expected {what}, got {value:?}");
    Ok(match column.logical {
        L::Uuid => Bind::Uuid(
            value
                .as_str()
                .ok_or_else(|| wrong("a uuid"))?
                .parse()
                .map_err(|e| format!("{e}"))?,
        ),
        L::Pg(_) => {
            return Err(
                "a PostgreSQL-specific column type (range, network, geometric, ..) has no \
                        fixture literal; insert the row with the model's create"
                    .into(),
            );
        }
        L::Array(element) => {
            let Yaml::Sequence(items) = value else {
                return Err(wrong("a list"));
            };
            let mut binds = Vec::new();
            for item in items {
                binds.push(
                    element_bind(element, item)
                        .map_err(|()| wrong("a list of the column's element type"))?,
                );
            }
            Bind::Array(element, binds)
        }
        _ => return Err(wrong("a value of the column's type")),
    })
}

/// `YAML.dump(value)` as Psych writes it: a `---` document start, then the block form.
fn yaml_dump(value: &Yaml) -> std::result::Result<String, String> {
    let body = serde_yaml::to_string(value).map_err(|e| e.to_string())?;
    Ok(format!("---\n{body}"))
}

fn element_bind(element: Element, item: &Yaml) -> std::result::Result<Bind, ()> {
    match element {
        Element::Bool
        | Element::SmallInt
        | Element::Integer
        | Element::BigInt
        | Element::Real
        | Element::Double => element_number_bind(element, item),
        Element::NaiveDateTime | Element::Timestamp | Element::Date | Element::Time => {
            element_time_bind(element, item)
        }
        Element::Text
        | Element::Bytes
        | Element::Uuid
        | Element::Decimal
        | Element::Enum(..)
        | Element::Json => element_text_bind(element, item),
    }
}

/// [`element_bind`] for the boolean and numeric elements.
fn element_number_bind(element: Element, item: &Yaml) -> std::result::Result<Bind, ()> {
    Ok(match element {
        Element::Bool => Bind::Bool(item.as_bool().ok_or(())?),
        Element::SmallInt => Bind::I16(i16::try_from(item.as_i64().ok_or(())?).map_err(|_| ())?),
        Element::Integer => Bind::I32(i32::try_from(item.as_i64().ok_or(())?).map_err(|_| ())?),
        Element::BigInt => Bind::I64(item.as_i64().ok_or(())?),
        #[allow(clippy::cast_possible_truncation, reason = "the column holds an f32")]
        Element::Real => Bind::F32(item.as_f64().ok_or(())? as f32),
        Element::Double => Bind::F64(item.as_f64().ok_or(())?),
        _ => return Err(()),
    })
}

/// [`element_bind`] for the date-time elements.
fn element_time_bind(element: Element, item: &Yaml) -> std::result::Result<Bind, ()> {
    Ok(match element {
        Element::NaiveDateTime => {
            let text = scalar_text(item).ok_or(())?;
            Bind::NaiveDateTime(parse_timestamp(&text).map_err(|_| ())?.naive_utc())
        }
        Element::Timestamp => {
            Bind::Timestamp(parse_timestamp(&scalar_text(item).ok_or(())?).map_err(|_| ())?)
        }
        Element::Date => Bind::Date(scalar_text(item).ok_or(())?.parse().map_err(|_| ())?),
        Element::Time => Bind::Time(scalar_text(item).ok_or(())?.parse().map_err(|_| ())?),
        _ => return Err(()),
    })
}

/// [`element_bind`] for the text, uuid, decimal, enum and JSON elements.
fn element_text_bind(element: Element, item: &Yaml) -> std::result::Result<Bind, ()> {
    Ok(match element {
        Element::Text => Bind::Text(scalar_text(item).ok_or(())?),
        Element::Bytes => Bind::Bytes(scalar_text(item).ok_or(())?.into_bytes()),
        Element::Uuid => Bind::Uuid(item.as_str().ok_or(())?.parse().map_err(|_| ())?),
        Element::Decimal => Bind::Decimal(scalar_text(item).ok_or(())?.parse().map_err(|_| ())?),
        Element::Enum(ty, _) => Bind::Enum(ty, scalar_text(item).ok_or(())?),
        Element::Json => {
            Bind::Json(serde_json::from_str(&scalar_text(item).ok_or(())?).map_err(|_| ())?)
        }
        _ => return Err(()),
    })
}
// reason: midnight is a valid time

#[allow(clippy::expect_used, reason = "midnight exists on every date")]
fn parse_timestamp(text: &str) -> std::result::Result<Timestamp, String> {
    if let Ok(t) = chrono::DateTime::parse_from_rfc3339(text) {
        return Ok(t.with_timezone(&chrono::Utc));
    }
    for format in ["%Y-%m-%d %H:%M:%S%.f", "%Y-%m-%dT%H:%M:%S%.f"] {
        if let Ok(t) = chrono::NaiveDateTime::parse_from_str(text, format) {
            return Ok(t.and_utc());
        }
    }
    if let Ok(d) = chrono::NaiveDate::parse_from_str(text, "%Y-%m-%d") {
        return Ok(d.and_hms_opt(0, 0, 0).expect("midnight").and_utc());
    }
    Err(format!("`{text}` is not a timestamp"))
}

/// The join table a `has_and_belongs_to_many` relation names.
fn join_table_of<R: Relation>(_relation: R) -> &'static str {
    habtm_hops::<R>().0
}

/// The join table's column that points at the relation's source, and the one that points at its
/// target.
fn habtm_columns<R: Relation>() -> (&'static str, &'static str) {
    let (_, source, target) = habtm_hops::<R>();
    (source, target)
}

fn habtm_hops<R: Relation>() -> (&'static str, &'static str, &'static str) {
    let hops = R::hops();
    assert!(
        R::KIND == "has_and_belongs_to_many" && hops.len() == 2,
        "fixtures: a join table needs a has_and_belongs_to_many, not `{}`",
        R::NAME
    );
    (hops[0].to_table, hops[0].to_col, hops[1].from_col)
}

/// Rails' `disable_referential_integrity` for the length of a load, so a fixture file may
/// come before the rows it references: SQLite defers every foreign key to the commit
/// (`PRAGMA defer_foreign_keys`, which a transaction resets by itself); PostgreSQL turns the
/// constraint triggers off for the transaction (`session_replication_role = replica`, a superuser
/// setting, as Rails' `ALTER TABLE .. DISABLE TRIGGER ALL` is) and defers what it can otherwise.
/// Inside a transaction only.
async fn disable_referential_integrity(db: Erased<'_>) -> Result<()> {
    match db.dialect() {
        Dialect::Sqlite => {
            db.__execute(plain("PRAGMA defer_foreign_keys = ON"))
                .await?;
        }
        Dialect::Postgres => {
            db.__execute(plain("SET CONSTRAINTS ALL DEFERRED")).await?;
            if superuser(db).await? {
                db.__execute(plain("SET LOCAL session_replication_role = replica"))
                    .await?;
            }
        }
    }
    Ok(())
}

/// The foreign-key triggers back on once the rows are written.
async fn restore_referential_integrity(db: Erased<'_>) -> Result<()> {
    if db.dialect() == Dialect::Postgres && superuser(db).await? {
        db.__execute(plain("SET LOCAL session_replication_role = DEFAULT"))
            .await?;
    }
    Ok(())
}

async fn superuser(db: Erased<'_>) -> Result<bool> {
    let rows = crate::raw::query::<(String,)>("SHOW is_superuser")
        .__in_all(&db)
        .await?;
    Ok(rows.first().is_some_and(|r| r.0 == "on"))
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]
mod tests {
    use super::*;

    #[test]
    fn base64_round_trips_and_binary_tags_parse() {
        for bytes in [&b""[..], b"f", b"fo", b"foo", b"foob", b"\xff\x00\x10"] {
            assert_eq!(base64_decode(&base64_encode(bytes)).unwrap(), bytes);
        }
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
        for text in ["!binary \"Zm9v\"", "!binary |\n  Zm9v\n"] {
            let Yaml::Tagged(t) = serde_yaml::from_str::<Yaml>(text).unwrap() else {
                panic!("{text} is not tagged");
            };
            assert!(is_binary_tag(&t.tag), "{}", t.tag);
        }
    }

    #[test]
    fn identify_is_zlibs_crc32_modulo_max_id() {
        // Rails: `ActiveRecord::FixtureSet.identify(:david)` => 1_059_351_516 % 1_073_741_823.
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(identify("david"), i64::from(crc32(b"david") % MAX_ID));
    }
}
