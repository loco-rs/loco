//! The oracle: Rails' recorded outcomes, served to the ports (PLAN §5.3).
//!
//! A port calls three functions and nothing else:
//!
//! - `check(key, &value)` — `value` must equal what Rails recorded at `key`;
//! - `check_err(key, &result)` — `result` must be the error Rails raised there;
//! - `check_sql(key, &sql)` — captured SQL must match Rails' SQL (§5.4).
//!
//! **Keys** name a line of the Rails test file: `"L703"` is the assertion on line
//! 703 (or the statement on line 703 that an assertion further down recorded as its
//! `at` line), `"L703#1"` its second occurrence; without `#n` the occurrence is
//! counted per test. In Arel tests the line is the one calling `to_sql`.
//!
//! **Nested keys** (D182): assertions Rails made *inside* an outer block
//! (`assert_no_queries { .. }`, `assert_queries_count(n) { .. }`, `assert_difference`)
//! are recorded under the outer record's `inner` list, which carries only `kind` and
//! `value` (no own line). Each is addressed by the outer key plus its index in that
//! list, with the kind recorded there: `"L703/2:assert_equal"` is the third inner assertion of the
//! block at line 703 and must be an `assert_equal` (`assert_not_x` names `refute_x`), `"L703#1/0:assert"`
//! the first inner of its second occurrence. A mismatched kind panics and a key without `:kind` is rejected. A nested key does not advance the outer
//! occurrence counter; without `#n` it addresses occurrence 0. Expected handling is
//! the same as for outer keys: volatile paths `inner[k].value..` mask that inner's
//! value, a recorded `__opaque` inner or a failed outer is a skip, and
//! `ORACLE_PERTURB=1` perturbs the inner value. `check_sql` does not take nested keys.
//!
//! The recorded trace is found from the running test's name, which is its manifest
//! id: manifest row -> `src` (Rails file and line) -> `oracle/traces/<dialect>/` ->
//! the trace test declared on that line. The dialect is `ORM_DIALECT` (`sqlite`, the
//! default, or `postgres`).
//!
//! A recorded value Rails marked volatile (clock, random ids) or opaque is a skip,
//! not a pass: it prints `oracle: SKIP` and is counted in the `ORACLE_REPORT` line.
//! `ORACLE_PERTURB=1` corrupts every expected value (KPI 4): a port that still
//! passes is hollow.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use serde_json::{json, Value};

use crate::ser::Ser;
use crate::sql::{self, Sql, Tok};

/// The database a run targets, from `ORM_DIALECT`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialect {
    /// `ORM_DIALECT=sqlite` (the default).
    Sqlite,
    /// `ORM_DIALECT=postgres`; needs `ORM_PG_URL`.
    Postgres,
}

impl Dialect {
    /// Every supported dialect.
    pub const ALL: [Self; 2] = [Self::Sqlite, Self::Postgres];

    /// The dialect of this run.
    ///
    /// # Panics
    /// On an `ORM_DIALECT` other than `sqlite` or `postgres`.
    #[must_use]
    pub fn current() -> Self {
        match std::env::var("ORM_DIALECT").as_deref() {
            Err(_) | Ok("" | "sqlite") => Self::Sqlite,
            Ok("postgres") => Self::Postgres,
            Ok(other) => panic!("ORM_DIALECT must be sqlite or postgres, not {other:?}"),
        }
    }

    /// The directory under `oracle/traces/` holding Active Record traces.
    #[must_use]
    pub const fn trace_dir(self) -> &'static str {
        match self {
            Self::Sqlite => "sqlite",
            Self::Postgres => "postgres",
        }
    }

    /// The key of an Arel compile's `dialects` object.
    #[must_use]
    pub const fn arel_key(self) -> &'static str {
        match self {
            Self::Sqlite => "sqlite",
            Self::Postgres => "postgresql",
        }
    }
}

/// The `loco-orm-conformance` package directory (holds `manifest/`, `oracle/`, `fixtures/`).
///
/// D268: this file is compiled into `loco-orm-conformance-core` (`crates/core/`), two levels below it.
#[must_use]
pub fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
}

fn perturb_on() -> bool {
    std::env::var("ORACLE_PERTURB").is_ok_and(|v| v == "1")
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

// ---- manifest, traces, mappings ---------------------------------------------------

/// One `[[test]]` row of the manifest.
#[derive(Clone, Debug)]
pub struct Row {
    /// Manifest id (= the Rust test name).
    pub id: String,
    /// Rails file relative to `activerecord/test/cases/` (area `activemodel`: `activemodel/test/cases/`).
    pub file: String,
    /// The line of the Rails test definition.
    pub line: u64,
    /// Area (= the test binary; `activemodel` has five, `am_*`).
    pub area: String,
    /// Rails method / `it` name as the manifest spells it.
    pub ruby: String,
    /// Rails test class.
    pub class: String,
    /// The dialects the row applies to (`dialects = [..]`); empty for all.
    pub dialects: Vec<String>,
    /// The row's `tags`.
    pub tags: Vec<String>,
}

fn manifest() -> &'static HashMap<String, Row> {
    static M: OnceLock<HashMap<String, Row>> = OnceLock::new();
    M.get_or_init(|| {
        let mut out = HashMap::new();
        let mut stack = vec![root().join("manifest")];
        while let Some(dir) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for e in entries.flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.extension().is_some_and(|x| x == "toml") {
                    read_shard(&p, &mut out);
                }
            }
        }
        out
    })
}

fn read_shard(path: &Path, out: &mut HashMap<String, Row>) {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let Ok(doc) = text.parse::<toml::Table>() else {
        return;
    };
    let Some(tests) = doc.get("test").and_then(toml::Value::as_array) else {
        return;
    };
    for t in tests {
        let s = |k: &str| {
            t.get(k)
                .and_then(toml::Value::as_str)
                .unwrap_or("")
                .to_owned()
        };
        let src = s("src");
        let Some((file, line)) = src.rsplit_once(':') else {
            continue;
        };
        let row = Row {
            id: s("id"),
            file: file.to_owned(),
            line: line.parse().unwrap_or(0),
            area: s("area"),
            ruby: s("ruby"),
            class: s("class"),
            dialects: t
                .get("dialects")
                .and_then(toml::Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|d| d.as_str().map(str::to_owned))
                .collect(),
            tags: t
                .get("tags")
                .and_then(toml::Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|d| d.as_str().map(str::to_owned))
                .collect(),
        };
        out.insert(row.id.clone(), row);
    }
}

/// The manifest row of a test id.
///
/// # Panics
/// When the id is not in the manifest.
#[must_use]
pub fn row(id: &str) -> &'static Row {
    manifest().get(id).unwrap_or_else(|| {
        panic!(
            "oracle: `{id}` is not a manifest id; a conformance test must be named \
             exactly after its manifest row"
        )
    })
}

fn trace_file(path: &Path) -> Arc<Value> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, Arc<Value>>>> = OnceLock::new();
    let mut cache = lock(CACHE.get_or_init(Mutex::default));
    cache
        .entry(path.to_owned())
        .or_insert_with(|| {
            let text = std::fs::read_to_string(path)
                .unwrap_or_else(|e| panic!("oracle: cannot read {}: {e}", path.display()));
            Arc::new(
                serde_json::from_str(&text)
                    .unwrap_or_else(|e| panic!("oracle: bad JSON in {}: {e}", path.display())),
            )
        })
        .clone()
}

/// Rails exception class -> loco-orm error label, from `oracle/mappings.toml` and then every
/// `oracle/mappings.d/*.toml` (one file per porting group; the directory may be missing).
fn exceptions() -> &'static HashMap<String, Vec<String>> {
    static M: OnceLock<HashMap<String, Vec<String>>> = OnceLock::new();
    M.get_or_init(|| {
        let oracle = root().join("oracle");
        let mut paths = vec![oracle.join("mappings.toml")];
        paths.extend(toml_files(&oracle.join("mappings.d")));
        let mut out = HashMap::new();
        for path in paths {
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            let doc: toml::Table = text
                .parse()
                .unwrap_or_else(|e| panic!("oracle: bad {}: {e}", path.display()));
            merge_exceptions(&doc, &path, &mut out);
        }
        out
    })
}

/// The `.toml` files of `dir`, sorted by name; none when the directory is missing.
fn toml_files(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "toml"))
        .collect();
    files.sort();
    files
}

/// Add the `[exceptions]` of one mappings file. Two files may both map a class, but only to the
/// same error, so no file changes what another one says.
fn merge_exceptions(doc: &toml::Table, path: &Path, out: &mut HashMap<String, Vec<String>>) {
    let table = doc.get("exceptions").and_then(toml::Value::as_table);
    for (class, v) in table.into_iter().flatten() {
        let Some(v) = v.as_str() else { continue };
        // A value may name alternatives, `"Error::Database | Error::NotFound"`: a catch-all
        // Rails class (`StandardError`) is any of them (D2008).
        let labels: Vec<String> = v.split('|').map(|alt| variant_label(alt.trim())).collect();
        let held = out.entry(class.clone()).or_insert_with(|| labels.clone());
        assert!(
            *held == labels,
            "oracle: {}: `{class}` is mapped to another error in an earlier file",
            path.display()
        );
    }
}

/// `"Error::NotFound"` -> `"not_found"` (the variant's `Error::label`).
fn variant_label(variant: &str) -> String {
    let name = variant.rsplit("::").next().unwrap_or(variant);
    let mut out = String::new();
    for (i, ch) in name.chars().enumerate() {
        if ch.is_ascii_uppercase() {
            if i > 0 {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

#[derive(Clone, Debug)]
struct Equivalence {
    test: String,
    key: String,
    dialect: String,
    reason: String,
    rails: Vec<Tok>,
    loco: Vec<Tok>,
}

fn equivalences() -> &'static [Equivalence] {
    static E: OnceLock<Vec<Equivalence>> = OnceLock::new();
    E.get_or_init(|| {
        // `manifest/sql-equivalences.toml`, then every `manifest/sql-equivalences.d/*.toml`
        // (one file per unit, sorted by name; the directory may be missing).
        let manifest = root().join("manifest");
        let mut paths = vec![manifest.join("sql-equivalences.toml")];
        paths.extend(toml_files(&manifest.join("sql-equivalences.d")));
        let mut rows: Vec<toml::Value> = Vec::new();
        for path in paths {
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            let doc: toml::Table = text
                .parse()
                .unwrap_or_else(|e| panic!("oracle: bad {}: {e}", path.display()));
            if let Some(a) = doc.get("equivalent").and_then(toml::Value::as_array) {
                rows.extend(a.iter().cloned());
            }
        }
        rows.iter()
            .map(|t| {
                let s = |k: &str| {
                    t.get(k)
                        .and_then(toml::Value::as_str)
                        .unwrap_or("")
                        .to_owned()
                };
                Equivalence {
                    test: s("test"),
                    key: s("key"),
                    dialect: s("dialect"),
                    reason: s("reason"),
                    rails: sql::tokens(&s("rails")),
                    loco: sql::tokens(&s("loco")),
                }
            })
            .collect()
    })
}

// ---- per-test state ----------------------------------------------------------------

#[derive(Debug, Default, Clone)]
struct Tally {
    checks: u32,
    skips: u32,
    identical: u32,
    fragment: u32,
    equivalent: u32,
    /// The checks that took a yes or no from the port ([`check_held`] and the like).
    held: Vec<Value>,
    /// The Rails assertions the port leaves out, each with the reason ([`unchecked`]).
    unchecked: Vec<Value>,
    /// `known_gap` stopped the test: its report line is written, and no check is owed.
    gapped: bool,
}

impl Tally {
    /// Counts a check that took a yes or no from the port, with what Rails recorded there (D3947).
    fn hold(&mut self, key: &str, rec: &Value) {
        self.checks += 1;
        self.held.push(json!({
            "key": key,
            "kind": rec["kind"],
            "answer": answer_of(rec),
        }));
    }
}

/// What a check that takes only a yes or no leaves out of the recorded assertion: `yes-no` nothing,
/// Rails asserted no more; `unrecorded` a value the trace does not hold in a form to compare, so the
/// port compares its own two values; `recorded` a value `check` could compare.
fn answer_of(rec: &Value) -> &'static str {
    const YES_NO: [&str; 14] = [
        "assert",
        "refute",
        "assert_nil",
        "refute_nil",
        "assert_empty",
        "refute_empty",
        "assert_predicate",
        "refute_predicate",
        "assert_nothing_raised",
        "assert_instance_of",
        "assert_kind_of",
        "assert_respond_to",
        "assert_same",
        "refute_same",
    ];
    let shapeless = |v: &Value| {
        let text = v.to_string();
        ["\"__object\"", "\"__opaque\"", "\"__masked\""]
            .iter()
            .any(|mark| text.contains(mark))
    };
    if YES_NO.contains(&rec["kind"].as_str().unwrap_or("")) {
        return "yes-no";
    }
    match expected_of(rec) {
        Expected::Value(v) if !shapeless(&v) => "recorded",
        _ => "unrecorded",
    }
}

struct State {
    id: String,
    dialect: Dialect,
    arel: bool,
    trace: Value,
    file: PathBuf,
    seen: HashMap<(u64, bool), usize>,
    tally: Tally,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

/// Start serving the trace of test `id` (called by [`crate::db::Cx`]).
///
/// # Panics
/// When the id has no manifest row or no recorded trace.
pub fn begin(id: &str, dialect: Dialect) {
    let (arel, trace, file) = served(id, dialect);
    *lock(&STATE) = Some(State {
        id: id.to_owned(),
        dialect,
        arel,
        trace,
        file,
        seen: HashMap::new(),
        tally: Tally::default(),
    });
}

/// Serve the rest of this test from the trace Rails recorded in another class: a module test
/// that Rails runs in several classes (`TestAutosaveAssociationOn…`) is recorded once per class
/// on the same line, and the base class serves the row by default. `class_part` is a substring
/// of the wanted class name; later `check` calls read that class's assertions from occurrence 0.
///
/// # Panics
/// When no test on the row's line is recorded in a class containing `class_part`.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
pub fn use_class(class_part: &str) {
    use_trace(&format!("a class containing {class_part:?}"), |t| {
        t["class"].as_str().is_some_and(|c| c.contains(class_part))
    });
}

/// Serve the rest of this test from the trace of the Rails test called `name`: a loop around
/// `define_method("test_#{x}_..")` defines several tests on the row's line, and the first one
/// recorded serves the row by default. Later `check` calls read from occurrence 0.
///
/// # Panics
/// When no test on the row's line is recorded under that name.
pub fn use_test(name: &str) {
    use_trace(&format!("a test called {name:?}"), |t| {
        t["name"].as_str() == Some(name)
    });
}

/// Serve the rest of this test from the first trace on the row's line that is `wanted`.
#[allow(
    clippy::significant_drop_tightening,
    reason = "the guard is held for the whole test step on purpose"
)]
fn use_trace(what: &str, wanted: impl Fn(&Value) -> bool) {
    let mut guard = lock(&STATE);
    let st = guard
        .as_mut()
        .unwrap_or_else(|| panic!("oracle: {what} was asked for outside a test"));
    let line = row(&st.id).line;
    let doc = trace_file(&st.file);
    let picked = doc["tests"]
        .as_array()
        .map_or(&[][..], Vec::as_slice)
        .iter()
        .find(|t| t["line"].as_u64() == Some(line) && wanted(t))
        .cloned()
        .unwrap_or_else(|| panic!("oracle: `{}`: no trace on line {line} of {what}", st.id));
    st.trace = picked;
    st.seen.clear();
}

/// The dialect of the test in progress, if one is.
#[must_use]
pub fn current_dialect() -> Option<Dialect> {
    lock(&STATE).as_ref().map(|st| st.dialect)
}

/// Whether Rails skipped this test on the current dialect.
///
/// `skip if current_adapter?(..)` or `skip unless supports_..?` records the
/// outcome `skip` there. A port starts with `if oracle::rails_skipped() { return; }` instead of
/// matching on the dialect itself, so the skip is Rails' recorded one and the
/// report counts it as a skip, not as a test that checked nothing.
///
/// # Panics
/// When the test has no manifest row or no recorded trace on this dialect.
#[must_use]
pub fn rails_skipped() -> bool {
    let id = crate::db::test_id();
    let dialect = Dialect::current();
    // A class Rails defines only for some adapters (`if supports_..?` around
    // the class) has no test at all on this dialect's line: also a Rails skip,
    // as long as another dialect did record it.
    // A row the manifest tags `adapter:other-only` (a class Rails defines only under an adapter
    // that is not recorded, e.g. `if current_adapter?(:Mysql2Adapter)`) is on no dialect's
    // trace: the trace files exist, the line is absent. Any other row with no trace is a
    // wrong manifest entry and fails.
    let skipped = recorded_on(&id, dialect).map_or_else(
        || {
            Dialect::ALL
                .iter()
                .any(|d| *d != dialect && recorded_on(&id, *d).is_some())
                || (row(&id).tags.iter().any(|t| t == "adapter:other-only")
                    && Dialect::ALL.iter().all(|d| trace_exists(&id, *d)))
        },
        |outcome| outcome == "skip",
    );
    // A row declared for other dialects only (`dialects = ["postgres"]`) is a Rails
    // skip here: the Arel traces are shared, so they cannot say so themselves.
    let other = {
        let dialects = &row(&id).dialects;
        !dialects.is_empty() && !dialects.iter().any(|d| d == dialect.trace_dir())
    };
    if !skipped && !other {
        return false;
    }
    write_report(&json!({
        "id": id,
        "dialect": dialect.trace_dir(),
        "perturb": perturb_on(),
        "checks": 0,
        "skips": 1,
        "rails_skipped": true,
        "failed": false,
    }));
    // A port that asks after opening its `Cx` has been reported here: `end` writes nothing more.
    mark_reported(&mut lock(&STATE), &crate::db::test_id());
    true
}

/// Whether the PostgreSQL 18 server is missing: `ORM_PG18_URL` is unset.
///
/// A few PostgreSQL rows were recorded on PostgreSQL 18 with `pg_hint_plan` loaded (D3770):
/// Rails defines them only on that server (`if database_version >= 18_00_00`,
/// `if supports_optimizer_hints?`). They run on [`crate::db::Cx::pg18`] / `Mig::pg18`, never on
/// `ORM_PG_URL`. Such a port starts with `if rails_skipped() || pg18_missing() { return; }`:
/// without the server it stops, says why on stderr, and the report counts a skip, not a pass.
#[must_use]
pub fn pg18_missing() -> bool {
    let var = crate::db::Cluster::Pg18.var();
    if std::env::var(var).is_ok_and(|u| !u.is_empty()) {
        return false;
    }
    let id = crate::db::test_id();
    eprintln!(
        "oracle: `{id}` skipped: it needs the PostgreSQL 18 server (VIRTUAL generated columns, pg_hint_plan); set {var}"
    );
    write_report(&json!({
        "id": id,
        "dialect": Dialect::current().trace_dir(),
        "perturb": perturb_on(),
        "checks": 0,
        "skips": 1,
        "pg18_missing": true,
        "failed": false,
    }));
    mark_reported(&mut lock(&STATE), &crate::db::test_id());
    true
}

/// Whether this is a known gap: Rails runs the test on `dialect` and
/// loco-orm cannot yet pass it there.
///
/// On that dialect the port stops, and the report records it as a gap (no check,
/// so the KPIs count it as not passing). `gap` names its row in GAPS-PP.md or `gaps/<group>.md`.
/// A port whose other assertions hold checks them first and calls this last.
/// Remove the call when the gap is built.
#[must_use]
pub fn known_gap(dialect: Dialect, gap: &str) -> bool {
    if Dialect::current() != dialect {
        return false;
    }
    write_report(&json!({
        "id": crate::db::test_id(),
        "dialect": dialect.trace_dir(),
        "perturb": perturb_on(),
        "checks": 0,
        "skips": 0,
        "gap": gap,
        "failed": false,
    }));
    mark_reported(&mut lock(&STATE), &crate::db::test_id());
    true
}

/// [`known_gap`] `model-inheritance`, on both databases: the test declares something on a parent model (an attribute,
/// an alias, an enum) and reads it through a child, which here declares what it has itself.
#[must_use]
pub fn inheritance_gap() -> bool {
    known_gap(Dialect::current(), "model-inheritance")
}

/// Test `id` has written its own report line: [`end`] writes no second one for it. The state may
/// belong to another test, running on another thread while this one stops before it opens its `Cx`.
fn mark_reported(state: &mut Option<State>, id: &str) {
    if let Some(st) = state.as_mut().filter(|st| st.id == id) {
        st.tally.gapped = true;
    }
}

/// The recorded outcome of test `id` on `dialect`, or `None` when the trace has
/// no test on its line.
/// The trace path (without `.json`) of a row's Rails file on `dialect`. The shared module
/// `json_shared_test_cases.rb` has no tests of its own: Rails runs them inside the adapters'
/// `json_test.rb` classes (D265), whose traces serve its rows.
fn trace_rel(row: &Row, dialect: Dialect) -> String {
    let rel = row.file.strip_suffix(".rb").unwrap_or(&row.file);
    if rel == "json_shared_test_cases" {
        return match dialect {
            Dialect::Sqlite => "adapters/sqlite3/json_test",
            Dialect::Postgres => "adapters/postgresql/json_test",
        }
        .to_owned();
    }
    rel.to_owned()
}

/// The trace file of an Active Record `rel` on `dialect`. A SQLite run with
/// `ORM_REVERSE_UNORDERED_SELECTS=1` (`PRAGMA reverse_unordered_selects = ON`) reads
/// `oracle/traces/sqlite-rev/<rel>.json` when one exists: rows whose Rails result depends on scan
/// order are recorded again with the same pragma on (`ORACLE_REVERSE_UNORDERED=1`, D3025).
fn trace_path(rel: &str, dialect: Dialect) -> PathBuf {
    if dialect.trace_dir() == "sqlite"
        && std::env::var("ORM_REVERSE_UNORDERED_SELECTS").is_ok_and(|v| v == "1")
    {
        let rev = root().join(format!("oracle/traces/sqlite-rev/{rel}.json"));
        if rev.exists() {
            return rev;
        }
    }
    root().join(format!("oracle/traces/{}/{rel}.json", dialect.trace_dir()))
}

/// The trace file serving `row` on `dialect`. Arel and `ActiveModel` do not touch the database, so
/// each has one set of traces for both dialects.
fn trace_of(row: &Row, dialect: Dialect) -> PathBuf {
    let rel = trace_rel(row, dialect);
    match row.area.as_str() {
        "arel" => {
            let rel = rel.strip_prefix("arel/").unwrap_or(&rel);
            root().join(format!("oracle/traces/arel/{rel}.json"))
        }
        "activemodel" => root().join(format!("oracle/traces/am/{rel}.json")),
        _ => trace_path(&rel, dialect),
    }
}

/// Whether the Rails file of test `id` has a trace on `dialect` (the test itself may be absent).
fn trace_exists(id: &str, dialect: Dialect) -> bool {
    trace_of(row(id), dialect).exists()
}

fn recorded_on(id: &str, dialect: Dialect) -> Option<String> {
    let row = row(id);
    let file = trace_of(row, dialect);
    if !file.exists() {
        return None;
    }
    let doc = trace_file(&file);
    doc["tests"]
        .as_array()?
        .iter()
        .find(|t| t["line"].as_u64() == Some(row.line))
        .map(|t| t["outcome"].as_str().unwrap_or("pass").to_owned())
}

/// The test on `line` that another test defines and runs (`Class.new(TestCase) { def test_x .. }.new(:test_x).run`):
/// the running test's trace with only the inner test's assertions.
fn nested_test(tests: &[Value], line: u64) -> Option<Value> {
    tests.iter().find_map(|outer| {
        let inner = outer["nested"]
            .as_array()?
            .iter()
            .find(|n| n["line"].as_u64() == Some(line))?;
        let at = |key: &str| {
            inner[key]
                .as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .unwrap_or(0)
        };
        let mut trace = outer.clone();
        trace["name"] = inner["name"].clone();
        trace["line"] = json!(line);
        trace["assertions"] = outer["assertions"]
            .as_array()?
            .iter()
            .skip(at("first"))
            .take(at("count"))
            .cloned()
            .collect();
        Some(trace)
    })
}

fn write_report(line: &Value) {
    if let Ok(path) = std::env::var("ORACLE_REPORT")
        && !path.is_empty()
        && let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
    {
        let _ = write_line(&mut f, line);
    }
}

/// One JSON line in one `write`: several threads and processes append to the same file, and
/// `writeln!` of a `Value` writes it piece by piece.
fn write_line(out: &mut impl std::io::Write, line: &Value) -> std::io::Result<()> {
    out.write_all(format!("{line}\n").as_bytes())
}

/// The trace serving test `id` on `dialect`: (is Arel, trace, trace file).
fn served(id: &str, dialect: Dialect) -> (bool, Value, PathBuf) {
    let row = row(id);
    let arel = row.area == "arel";
    // An ActiveModel `#{…}` template serves the assertions of every expansion too.
    let every = arel || row.area == "activemodel";
    let file = trace_of(row, dialect);
    // A row the manifest declares for other dialects only (`dialects = ["postgres"]`) has no
    // trace here: it is served as Rails' skip, so the port's `rails_skipped()` returns early.
    if !row.dialects.is_empty() && !row.dialects.iter().any(|d| d == dialect.trace_dir()) {
        return (
            arel,
            json!({ "outcome": "skip", "line": row.line, "assertions": [] }),
            file,
        );
    }
    let doc = trace_file(&file);
    let tests = doc["tests"].as_array().map_or(&[][..], Vec::as_slice);
    let at_line: Vec<&Value> = tests
        .iter()
        .filter(|t| t["line"].as_u64() == Some(row.line))
        .collect();
    let trace = match at_line.as_slice() {
        [one] => (*one).clone(),
        [] => nested_test(tests, row.line).unwrap_or_else(|| {
            panic!(
                "oracle: no trace test on line {} of {} for `{id}`",
                row.line,
                file.display()
            )
        }),
        many => {
            let named: Vec<&&Value> = many
                .iter()
                .filter(|t| {
                    let name = t["name"].as_str().unwrap_or("");
                    let bare = strip_numbering(name);
                    row.ruby.ends_with(bare)
                })
                .collect();
            match named.as_slice() {
                [one] => (**one).clone(),
                // An Arel `#{…}` template (`math_test.rb`'s `[:*, :/].each`) expands
                // to one Rails test per value, all declared on this line: the row
                // serves their compiles in order, so `"L25"` is the first value's
                // and the next `"L25"` the second's.
                [] if every && row.ruby.contains("#{") => {
                    let compiles: Vec<Value> = many
                        .iter()
                        .flat_map(|t| t["compiles"].as_array().cloned().unwrap_or_default())
                        .collect();
                    // The expansions' assertions follow in the same order (an `assert` on
                    // the template's own line), numbered afresh per line.
                    let mut per_line: std::collections::HashMap<u64, u64> =
                        std::collections::HashMap::new();
                    let assertions: Vec<Value> = many
                        .iter()
                        .flat_map(|t| t["assertions"].as_array().cloned().unwrap_or_default())
                        .map(|mut a| {
                            let n = per_line.entry(a["line"].as_u64().unwrap_or(0)).or_insert(0);
                            a["occurrence"] = json!(*n);
                            *n += 1;
                            a
                        })
                        .collect();
                    json!({ "line": row.line, "compiles": compiles, "assertions": assertions })
                }
                // A `define_method("test_…_#{fmt}")` template: the first expansion serves the row.
                [] if row.ruby.contains("#{") => (*many[0]).clone(),
                // An inherited test (`ForeignKeyChangeColumnWithPrefixTest <
                // ForeignKeyChangeColumnTest`) is recorded once per class on the
                // declaring line: the base class, recorded first, serves the row.
                [first, _, ..] if !arel => (**first).clone(),
                _ => panic!(
                    "oracle: {} trace tests on line {} of {} and none singled out by `{}` \
                     (a dynamic template; see PORTING.md)",
                    many.len(),
                    row.line,
                    file.display(),
                    row.ruby
                ),
            }
        }
    };
    (arel, trace, file)
}

fn strip_numbering(name: &str) -> &str {
    // "test_0003_should handle nil" -> "should handle nil"
    let rest = name.strip_prefix("test_").unwrap_or(name);
    match rest.split_once('_') {
        Some((n, tail)) if n.len() == 4 && n.bytes().all(|b| b.is_ascii_digit()) => tail,
        _ => name,
    }
}

/// Finish the current test: write its `ORACLE_REPORT` line and check that it ran
/// at least one oracle call.
///
/// # Panics
/// When the test made no oracle call at all (it would pass vacuously).
pub fn end() {
    let Some(st) = lock(&STATE).take() else {
        return;
    };
    let t = &st.tally;
    let panicking = std::thread::panicking();
    if t.gapped && !panicking {
        return;
    }
    {
        {
            let line = json!({
                "id": st.id,
                "dialect": st.dialect.trace_dir(),
                "perturb": perturb_on(),
                "checks": t.checks,
                "skips": t.skips,
                "held": t.held,
                "unchecked": t.unchecked,
                "sql": {"identical": t.identical, "fragment": t.fragment, "equivalent": t.equivalent},
                "failed": panicking,
            });
            write_report(&line);
        }
    }
    assert!(
        panicking || t.checks > 0 || t.skips > 0,
        "oracle: `{}` made no oracle call; a port must check something",
        st.id
    );
}

/// A parsed key: the Rails line, an explicit occurrence (`#n`) and, for an assertion
/// made inside an outer block (`assert_no_queries { .. }`), its index in the outer
/// record's `inner` list and the kind recorded there (`/k:kind`).
struct Key {
    line: u64,
    occ: Option<usize>,
    inner: Option<(usize, String)>,
}

fn parse_key(key: &str) -> Key {
    let bad = || -> ! {
        panic!("oracle: key {key:?} must look like \"L703\", \"L703#1\", \"L703/2:assert_equal\" or \"L703#1/2:refute\" (a nested key names the inner kind)")
    };
    let k = key.strip_prefix('L').unwrap_or_else(|| bad());
    let (k, inner) = k.split_once('/').map_or((k, None), |(l, i)| (l, Some(i)));
    let (line, occ) = k.split_once('#').map_or((k, None), |(l, o)| (l, Some(o)));
    let num = |t: &str| -> usize { t.parse().unwrap_or_else(|_| bad()) };
    Key {
        line: line.parse().unwrap_or_else(|_| bad()),
        occ: occ.map(num),
        inner: inner.map(|i| {
            let (k, kind) = i.split_once(':').unwrap_or_else(|| bad());
            (num(k), kind.to_owned())
        }),
    }
}

/// The recorded entry for `key`: an assertion (Active Record) or a compile (Arel).
fn lookup(st: &mut State, key: &str, sql_side: bool) -> Value {
    let Key {
        line,
        occ: explicit,
        inner,
    } = parse_key(key);
    if inner.is_some() {
        assert!(
            !sql_side,
            "oracle: `{}`: nested key {key} cannot address SQL",
            st.id
        );
    }
    // A nested key addresses a recorded outer block: it never advances the
    // occurrence counter of the outer line (write `#n` to pick a repeat).
    let occ = if inner.is_some() {
        explicit.unwrap_or(0)
    } else {
        let counter = st.seen.entry((line, sql_side)).or_insert(0);
        let occ = explicit.unwrap_or(*counter);
        *counter = occ + 1;
        occ
    };
    let list_key = if st.arel && sql_side {
        "compiles"
    } else {
        "assertions"
    };
    let list = st.trace[list_key].as_array().map_or(&[][..], Vec::as_slice);
    let on_line: Vec<&Value> = list
        .iter()
        .filter(|a| a["line"].as_u64() == Some(line))
        .collect();
    let found = if on_line.is_empty() {
        list.iter()
            .filter(|a| a["at"].as_u64() == Some(line))
            .nth(occ)
    } else if st.arel && sql_side {
        on_line.get(occ).copied()
    } else {
        on_line
            .iter()
            .find(|a| a["occurrence"].as_u64() == Some(occ as u64))
            .copied()
    };
    let found = found.cloned();
    if let (Some((k, kind)), Some(outer)) = (&inner, found.as_ref()) {
        return nested(&st.id, key, outer, *k, kind);
    }
    found.unwrap_or_else(|| {
        let mut lines: Vec<u64> = list.iter().filter_map(|a| a["line"].as_u64()).collect();
        lines.dedup();
        panic!(
            "oracle: `{}`: nothing recorded for key {key} (occurrence {occ}) in {}; \
             recorded lines: {lines:?}",
            st.id,
            st.file.display()
        )
    })
}

/// The assertion recorded inside an outer block, as an assertion record of its own:
/// the inner `kind` and `value`, the outer's `passed`, and the outer's volatile paths
/// that point into this inner (`inner[k].value..` becomes `value..`). Opaque is judged
/// on this inner value alone (the outer flag covers all of them).
fn nested(id: &str, key: &str, outer: &Value, k: usize, kind: &str) -> Value {
    let inner = outer["inner"].as_array().map_or(&[][..], Vec::as_slice);
    let rec = inner.get(k).unwrap_or_else(|| {
        panic!(
            "oracle: `{id}`: key {key}: the recorded block has {} inner assertion(s), none at index {k}",
            inner.len()
        )
    });
    // `assert_not_x` is recorded as `refute_x`.
    let want = kind
        .strip_prefix("assert_not")
        .map_or_else(|| kind.to_owned(), |r| format!("refute{r}"));
    assert!(
        rec["kind"].as_str() == Some(want.as_str()),
        "oracle: `{id}`: key {key}: inner {k} was recorded as {}, not {kind}",
        rec["kind"]
    );
    let prefix = format!("inner[{k}].");
    let mut paths = Vec::new();
    for p in outer["volatile_paths"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        if let Some(rest) = p.strip_prefix(&prefix) {
            paths.push(json!(rest));
        } else if p == format!("inner[{k}]") {
            paths.push(json!("value"));
        }
    }
    let mut a = json!({
        "kind": rec["kind"],
        "value": rec["value"],
        "passed": outer["passed"],
        "opaque": rec["value"].to_string().contains("\"__opaque\""),
    });
    if outer["volatile"] == Value::Bool(true) && !paths.is_empty() {
        a["volatile"] = Value::Bool(true);
        a["volatile_paths"] = Value::Array(paths);
    }
    a
}

// ---- expected values ---------------------------------------------------------------

enum Expected {
    Value(Value),
    Skip(String),
}

fn arg(a: &Value, i: usize) -> Option<Value> {
    a["expected"]["args"].get(i).cloned()
}

fn expected_of(a: &Value) -> Expected {
    if a["passed"] == Value::Bool(false) {
        return Expected::Skip("the Rails assertion itself failed".into());
    }
    if a["opaque"] == Value::Bool(true) {
        return Expected::Skip("Rails recorded an opaque value".into());
    }
    let kind = a["kind"].as_str().unwrap_or("");
    let (root, v) = match kind {
        "assert_difference" => ("expected", arg(a, 1).unwrap_or_else(|| json!(1))),
        "assert_no_difference" | "assert_no_queries" => ("expected", json!(0)),
        "assert_queries_count" => ("expected", arg(a, 0).unwrap_or(Value::Null)),
        // The recorder wrote the watched value itself.
        "assert_changes" | "assert_no_changes" if a["typed"] == Value::Bool(true) => {
            ("value", a["value"].clone())
        }
        "assert_changes" | "assert_no_changes" => {
            let e = &a["expected"];
            let mut m = serde_json::Map::new();
            for k in ["from", "to"] {
                if let Some(v) = e.get(k) {
                    m.insert(k.into(), v.clone());
                }
            }
            if m.is_empty() {
                return Expected::Skip(format!("{kind} recorded no from/to value"));
            }
            ("expected", Value::Object(m))
        }
        _ => ("value", a["value"].clone()),
    };
    let mut v = v;
    if a["volatile"] == Value::Bool(true) {
        for p in a["volatile_paths"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            if p == root {
                return Expected::Skip(format!("volatile ({p})"));
            }
            if let Some(rest) = p.strip_prefix(root) {
                mask(&mut v, rest);
            }
        }
    }
    Expected::Value(v)
}

/// Replace the part of `v` at the recorder's path (`[0].attributes.updated_at`)
/// with a mask that matches anything.
fn mask(v: &mut Value, path: &str) {
    let mut cur = v;
    let mut rest = path;
    while !rest.is_empty() {
        let next = if let Some(r) = rest.strip_prefix('[') {
            let (n, r) = r.split_once(']').unwrap_or((r, ""));
            rest = r;
            match n.parse::<usize>().ok().and_then(|i| cur.get_mut(i)) {
                Some(x) => x,
                None => return,
            }
        } else {
            let r = rest.strip_prefix('.').unwrap_or(rest);
            let end = r.find(['.', '[']).unwrap_or(r.len());
            let (k, r2) = r.split_at(end);
            rest = r2;
            match cur.get_mut(k) {
                Some(x) => x,
                None => return,
            }
        };
        cur = next;
    }
    *cur = json!({ "__masked": true });
}

/// `ORACLE_PERTURB=1`: a value that differs from `v` wherever `v` is compared.
#[allow(
    clippy::same_functions_in_if_condition,
    reason = "the repeated call is deliberate: the condition is re-read after the first branch ran"
)]
fn perturb(v: &Value) -> Value {
    match v {
        Value::Null => json!("__perturbed"),
        Value::Bool(b) => Value::Bool(!b),
        Value::Number(n) => n.as_i64().map_or_else(
            || {
                // One more is the same float for a number past 2^53.
                let n = n.as_f64().unwrap_or(0.0);
                json!(if n.abs() < 1e15 { n + 1.0 } else { n * 2.0 })
            },
            |i| json!(i.wrapping_add(1)),
        ),
        Value::String(s) => Value::String(format!("{s}\u{2060}perturbed")),
        Value::Array(a) => {
            let mut a = a.clone();
            a.push(json!("__perturbed"));
            Value::Array(a)
        }
        Value::Object(o) => {
            let mut o = o.clone();
            if o.contains_key("__masked") {
                return json!("__perturbed");
            }
            if let Some(Value::String(c)) = o.get("__exception") {
                o.insert("__exception".into(), json!(format!("{c}Perturbed")));
            } else if o.get("__exception") == Some(&Value::Null) {
                // An anonymous exception class (`Class.new(StandardError)`) is recorded as null.
                o.insert("__exception".into(), json!("AnonymousPerturbed"));
            } else if let Some(Value::String(b)) = o.get("__binary") {
                // Compared as decoded bytes, so the marker key alone would not differ (D2119).
                o.insert("__binary".into(), json!(format!("{b}AAAA")));
            } else if let Some(Value::String(d)) = o.get("__decimal") {
                o.insert("__decimal".into(), json!(format!("{d}1")));
            } else if let Some(Value::String(b)) = o.get("__binary") {
                // The bytes themselves change: a mark beside them would not.
                o.insert("__binary".into(), json!(format!("{b}AAAA")));
            } else if let Some(attrs) = o
                .get("attributes")
                .cloned()
                .filter(|_| o.contains_key("__record"))
            {
                o.insert("attributes".into(), perturb(&attrs));
            } else {
                o.insert("__perturbed".into(), Value::Bool(true));
            }
            Value::Object(o)
        }
    }
}

// ---- comparison --------------------------------------------------------------------

fn num_eq(a: &serde_json::Number, b: &serde_json::Number) -> bool {
    match (a.as_i64(), b.as_i64()) {
        (Some(x), Some(y)) => x == y,
        _ => match (a.as_u64(), b.as_u64()) {
            (Some(x), Some(y)) => x == y,
            _ => a.as_f64() == b.as_f64(),
        },
    }
}

fn binary(v: &Value) -> Option<Vec<u8>> {
    use base64::Engine as _;
    match v {
        Value::String(s) => Some(s.as_bytes().to_vec()),
        Value::Object(o) => base64::engine::general_purpose::STANDARD
            .decode(o.get("__binary")?.as_str()?)
            .ok(),
        _ => None,
    }
}

fn decimal_of(v: &Value) -> Option<rust_decimal::Decimal> {
    use std::str::FromStr as _;
    match v {
        Value::Object(o) => rust_decimal::Decimal::from_str(o.get("__decimal")?.as_str()?).ok(),
        Value::Number(n) => n
            .as_i64()
            .map(rust_decimal::Decimal::from)
            .or_else(|| rust_decimal::Decimal::from_str(&n.to_string()).ok()),
        _ => None,
    }
}

/// `Ok(())` when `actual` matches `expected`; otherwise the path of the first
/// difference.
fn compare(expected: &Value, actual: &Value, path: &str) -> Result<(), String> {
    let fail = || {
        Err(if path.is_empty() {
            "(root)".to_owned()
        } else {
            path.to_owned()
        })
    };
    match (expected, actual) {
        (Value::Object(e), _) if e.contains_key("__masked") => Ok(()),
        (Value::Number(a), Value::Number(b)) => {
            if num_eq(a, b) {
                Ok(())
            } else {
                fail()
            }
        }
        (Value::Object(e), Value::Object(a))
            if e.contains_key("__exception") && a.contains_key("__exception") =>
        {
            let class = e["__exception"].as_str().unwrap_or("");
            let got = a["__exception"].as_str().unwrap_or("");
            match exceptions().get(class) {
                Some(labels) if labels.iter().any(|label| label == got) => Ok(()),
                Some(_) => fail(),
                None => Err(format!(
                    "{path} (Rails raised {class}, which oracle/mappings.toml does not map)"
                )),
            }
        }
        (Value::Object(e), Value::Object(a))
            if e.contains_key("__record") && a.contains_key("__record") =>
        {
            compare(
                &e["attributes"],
                &a["attributes"],
                &format!("{path}.attributes"),
            )
        }
        (Value::Object(e), _) if e.contains_key("__decimal") => {
            // `BigDecimal("Infinity")` has no `Decimal`: the same text is the same value.
            if expected == actual
                || (decimal_of(expected).is_some() && decimal_of(expected) == decimal_of(actual))
            {
                Ok(())
            } else {
                fail()
            }
        }
        (Value::Object(e), _) if e.contains_key("__binary") => {
            if binary(expected) == binary(actual) {
                Ok(())
            } else {
                fail()
            }
        }
        (Value::Array(e), Value::Array(a)) => {
            if e.len() != a.len() {
                return Err(format!("{path} (length {} vs {})", e.len(), a.len()));
            }
            for (i, (x, y)) in e.iter().zip(a).enumerate() {
                compare(x, y, &format!("{path}[{i}]"))?;
            }
            Ok(())
        }
        (Value::Object(e), Value::Object(a)) => {
            let mut keys: Vec<&String> = e.keys().chain(a.keys()).collect();
            keys.sort();
            keys.dedup();
            for k in keys {
                match (e.get(k), a.get(k)) {
                    (Some(x), Some(y)) => compare(x, y, &format!("{path}.{k}"))?,
                    _ => return Err(format!("{path}.{k} (present on one side only)")),
                }
            }
            Ok(())
        }
        _ => {
            if expected == actual {
                Ok(())
            } else {
                fail()
            }
        }
    }
}

fn pretty(v: &Value) -> String {
    serde_json::to_string_pretty(v).unwrap_or_else(|_| v.to_string())
}

fn skip(st: &mut State, key: &str, why: &str) {
    st.tally.skips += 1;
    eprintln!("oracle: SKIP {} {key}: {why}", st.id);
}

fn verify(key: &str, actual: &Value, what: &str) {
    verify_as(key, actual, what, false);
}

/// Sort an array by the text of its elements (a collection whose order the
/// database leaves open); anything else is returned as it is.
fn sorted_array(v: &Value) -> Value {
    match v {
        Value::Array(items) => {
            let mut items = items.clone();
            items.sort_by_key(ToString::to_string);
            Value::Array(items)
        }
        // A relation (`{"__relation": .., "records": [..]}`): its records are the collection.
        Value::Object(map) if map.get("records").is_some_and(Value::is_array) => {
            let mut map = map.clone();
            if let Some(records) = map.get("records") {
                map.insert("records".to_owned(), sorted_array(records));
            }
            Value::Object(map)
        }
        other => other.clone(),
    }
}

/// In an unordered list a recorded `{"__masked": true}` stands for one element the recording could not pin down (a table
/// another test created). Each takes one actual element the recorded list does not otherwise hold: the masked entries are
/// dropped from the expected list and as many unmatched elements from the actual one. More unmatched than masks stay, and fail.
fn absorb_masked(expected: &mut Value, actual: &mut Value) {
    let (Value::Array(e), Value::Array(a)) = (expected, actual) else {
        return;
    };
    let masks = e.iter().filter(|x| x.get("__masked").is_some()).count();
    if masks == 0 {
        return;
    }
    e.retain(|x| x.get("__masked").is_none());
    let mut pool = e.clone();
    let mut unmatched = Vec::new();
    for (i, x) in a.iter().enumerate() {
        match pool.iter().position(|y| y == x) {
            Some(at) => {
                pool.swap_remove(at);
            }
            None => unmatched.push(i),
        }
    }
    for i in unmatched.into_iter().take(masks).rev() {
        a.remove(i);
    }
}

fn verify_as(key: &str, actual: &Value, what: &str, unordered: bool) {
    verify_masked(key, actual, what, unordered, None);
}

/// Replace `attr` of every record of a relation (`records[*].attributes.<attr>`) by the mask.
fn mask_record_attr(v: &mut Value, attr: &str) {
    // One record (`{"__record": .., "attributes": ..}`), not a relation of them.
    if let Some(cell) = v.get_mut("attributes").and_then(|a| a.get_mut(attr)) {
        *cell = json!({ "__masked": true });
    }
    let Some(rows) = v.get_mut("records").and_then(Value::as_array_mut) else {
        return;
    };
    for row in rows {
        if let Some(cell) = row.get_mut("attributes").and_then(|a| a.get_mut(attr)) {
            *cell = json!({ "__masked": true });
        }
    }
}

fn verify_masked(key: &str, actual: &Value, what: &str, unordered: bool, ids: Option<&str>) {
    let mut guard = lock(&STATE);
    let st = guard
        .as_mut()
        .unwrap_or_else(|| panic!("oracle: no test in progress; create a `Cx` first"));
    let a = lookup(st, key, false);
    let expected = match expected_of(&a) {
        Expected::Skip(why) => return skip(st, key, &why),
        Expected::Value(v) => v,
    };
    let expected = if perturb_on() {
        perturb(&expected)
    } else {
        expected
    };
    let (mut expected, mut actual) = if unordered {
        let (mut e, mut a) = (sorted_array(&expected), sorted_array(actual));
        absorb_masked(&mut e, &mut a);
        (e, a)
    } else {
        (expected, actual.clone())
    };
    if let Some(attr) = ids {
        mask_record_attr(&mut expected, attr);
        mask_record_attr(&mut actual, attr);
    }
    let actual = &actual;
    match compare(&expected, actual, "") {
        Ok(()) => st.tally.checks += 1,
        Err(at) => {
            let id = st.id.clone();
            let dialect = st.dialect.trace_dir();
            let kind = a["kind"].as_str().unwrap_or("?").to_owned();
            drop(guard);
            panic!(
                "oracle: {what} mismatch in `{id}` at {key} ({kind}, {dialect}), first difference at {at}\n\
                 --- Rails recorded\n{}\n+++ loco-orm produced\n{}",
                pretty(&expected),
                pretty(actual)
            );
        }
    }
}

/// A list of file paths Rails recorded for a copy (`copied.map(&:filename)`). Both sides are
/// compared relative to the destination folder: the port's paths lose `root` (the destination),
/// and a recording that still holds `<abs>/migrations/<dir>/<file>` loses everything up to the
/// file. The oracle text is never edited; the rewrite is only this comparison's.
///
/// # Panics
/// On a mismatch, with both lists.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[track_caller]
#[allow(
    clippy::option_if_let_else,
    reason = "the explicit match mirrors the Rails branch being ported"
)]
pub fn check_files_below(key: &str, files: &[std::path::PathBuf], root: &std::path::Path) {
    let mut guard = lock(&STATE);
    let st = guard
        .as_mut()
        .unwrap_or_else(|| panic!("oracle: no test in progress; create a `Cx` first"));
    let a = lookup(st, key, false);
    let expected = match expected_of(&a) {
        Expected::Skip(why) => return skip(st, key, &why),
        Expected::Value(v) => v,
    };
    let below = |v: &Value| -> Value {
        match v {
            Value::Array(items) => Value::Array(
                items
                    .iter()
                    .map(|i| match i.as_str() {
                        Some(t) => json!(match t.rsplit_once("/migrations/") {
                            // an older recording: `<abs>/migrations/<dir>/<file>`; the file is below `<dir>`
                            Some((_, rest)) => rest.split_once('/').map_or(rest, |(_, f)| f),
                            None => t,
                        }),
                        None => i.clone(),
                    })
                    .collect(),
            ),
            other => other.clone(),
        }
    };
    let expected = if perturb_on() {
        perturb(&expected)
    } else {
        expected
    };
    let expected = below(&expected);
    let actual = Value::Array(
        files
            .iter()
            .map(|f| {
                json!(f
                    .strip_prefix(root)
                    .unwrap_or(f)
                    .to_string_lossy()
                    .replace('\\', "/"))
            })
            .collect(),
    );
    match compare(&expected, &actual, "") {
        Ok(()) => st.tally.checks += 1,
        Err(at) => {
            let id = st.id.clone();
            let dialect = st.dialect.trace_dir();
            drop(guard);
            panic!(
                "oracle: file list mismatch in `{id}` at {key} ({dialect}), first difference at {at}\n\
                 --- Rails recorded\n{}\n+++ loco-orm produced\n{}",
                pretty(&expected),
                pretty(&actual)
            );
        }
    }
}

/// Rails' `assert_in_delta expected, actual, delta` on an instant the clock produced
/// (`Time.now.utc - 5.years`). Rails records the instant as volatile, so `check` would
/// skip it and a port would pass under `ORACLE_PERTURB`. Here both instants come from the
/// port, the recorded row must be an `assert_in_delta`, and the port must be within
/// `delta_secs`; perturbed, the expected instant moves a day and the check fails.
///
/// # Panics
/// When the recorded assertion is not an `assert_in_delta`, or the instants differ by more
/// than `delta_secs`.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[track_caller]
pub fn check_in_delta(
    key: &str,
    expected: chrono::NaiveDateTime,
    actual: chrono::NaiveDateTime,
    delta_secs: f64,
) {
    let mut guard = lock(&STATE);
    let st = guard
        .as_mut()
        .unwrap_or_else(|| panic!("oracle: no test in progress; create a `Cx` first"));
    let a = lookup(st, key, false);
    assert!(
        a["kind"].as_str() == Some("assert_in_delta"),
        "oracle: `{}`: {key} is a {} in Rails, not an assert_in_delta",
        st.id,
        a["kind"]
    );
    let expected = if perturb_on() {
        expected + chrono::Duration::days(1)
    } else {
        expected
    };
    #[allow(clippy::cast_precision_loss)]
    let apart = (actual - expected).num_milliseconds().abs() as f64 / 1000.0;
    if apart <= delta_secs {
        st.tally.checks += 1;
    } else {
        let id = st.id.clone();
        drop(guard);
        panic!(
            "oracle: instants differ in `{id}` at {key}: expected {expected} within {delta_secs}s of {actual}"
        );
    }
}

/// How two instants the clock produced are compared by [`check_instants`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Instants {
    /// Rails' `assert_equal a, b`.
    Equal,
    /// Rails' `assert_operator a, :<, b`.
    Before,
    /// Rails' `refute_equal a, b`.
    NotEqual,
    /// Rails' `assert_changes -> { attribute }` (no `from:` / `to:`): the instant read before
    /// the block differs from the one read after it.
    Changed,
}

impl Instants {
    /// The Rails assertion this relation stands for.
    const fn rails_kind(self) -> &'static str {
        match self {
            Self::Equal => "assert_equal",
            Self::Before => "assert_operator",
            Self::NotEqual => "refute_equal",
            Self::Changed => "assert_changes",
        }
    }

    /// Whether `a` and `b` relate as Rails' assertion demands.
    fn holds(self, a: chrono::NaiveDateTime, b: chrono::NaiveDateTime) -> bool {
        match self {
            Self::Equal => a == b,
            Self::Before => a < b,
            Self::NotEqual | Self::Changed => a != b,
        }
    }
}

/// Rails' `assert_equal` / `assert_operator .., :<, ..` on instants the clock produced (D165,
/// `assert_touching`). Rails records them as volatile, so `check` would skip them and a port
/// would pass under `ORACLE_PERTURB`. Here both instants come from the port, the recorded
/// row must be that assertion, and the port's instants must relate as Rails' did; perturbed,
/// the relation is reversed (`Before` needs `b < a`, `Equal` needs `a != b`) and the check fails.
///
/// # Panics
/// When the recorded assertion is not the named one, or the instants do not relate.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[track_caller]
pub fn check_instants(
    key: &str,
    how: Instants,
    a: chrono::NaiveDateTime,
    b: chrono::NaiveDateTime,
) {
    let mut guard = lock(&STATE);
    let st = guard
        .as_mut()
        .unwrap_or_else(|| panic!("oracle: no test in progress; create a `Cx` first"));
    let rec = lookup(st, key, false);
    let want = how.rails_kind();
    assert!(
        rec["kind"].as_str() == Some(want),
        "oracle: `{}`: {key} is a {} in Rails, not an {want}",
        st.id,
        rec["kind"]
    );
    let held = how.holds(a, b);
    let held = if perturb_on() { !held } else { held };
    if held {
        st.tally.checks += 1;
    } else {
        let id = st.id.clone();
        drop(guard);
        panic!(
            "oracle: instants do not relate as in Rails ({how:?}) in `{id}` at {key}: {a} / {b}"
        );
    }
}

/// Rails' `assert_not_nil instant` on a clock reading (`born_at = created_at` in a callback).
///
/// Rails records the instant as volatile, so `check` would skip it; here the port's own
/// reading must be present, the recorded row must be a `refute_nil`, and perturbed the
/// requirement flips (an absent reading is what passes), so a port that never read the
/// instant fails.
///
/// # Panics
/// When the recorded assertion is not a `refute_nil`, or the reading is absent.
#[track_caller]
pub fn check_instant_set(key: &str, actual: Option<chrono::NaiveDateTime>) {
    let mut guard = lock(&STATE);
    let st = guard
        .as_mut()
        .unwrap_or_else(|| panic!("oracle: no test in progress; create a `Cx` first"));
    let rec = lookup(st, key, false);
    assert!(
        rec["kind"].as_str() == Some("refute_nil"),
        "oracle: `{}`: {key} is a {} in Rails, not a refute_nil",
        st.id,
        rec["kind"]
    );
    let held = actual.is_some();
    let held = if perturb_on() { !held } else { held };
    if held {
        st.tally.checks += 1;
    } else {
        let id = st.id.clone();
        drop(guard);
        panic!("oracle: instant not set in `{id}` at {key}: {actual:?}");
    }
}

/// Rails' `assert_equal Date.today.to_fs(:db), ..` (D271). Rails' `Date.today` depends on the
/// day of the recording and is not marked volatile, so the trace holds that day and `check`
/// would pass only on it; the recorded value is therefore not compared. The recorded row must
/// still be an `assert_equal` of equal `YYYY-MM-DD` texts (a non-date value fails), the
/// port's text must be in that format, and it must equal `today`, the date of the harness
/// clock (`cx.db().now()`, which a `travel` moves). Perturbed, the expected day moves by one.
///
/// # Panics
/// When the recorded assertion is not an `assert_equal` of a date text, or `text` is not
/// `today` in that format.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[track_caller]
pub fn check_today(key: &str, text: &str, today: chrono::NaiveDate) {
    let mut guard = lock(&STATE);
    let st = guard
        .as_mut()
        .unwrap_or_else(|| panic!("oracle: no test in progress; create a `Cx` first"));
    let rec = lookup(st, key, false);
    assert!(
        rec["kind"].as_str() == Some("assert_equal"),
        "oracle: `{}`: {key} is a {} in Rails, not an assert_equal",
        st.id,
        rec["kind"]
    );
    let day = |v: &Value| {
        v.as_str()
            .and_then(|t| chrono::NaiveDate::parse_from_str(t, "%Y-%m-%d").ok())
    };
    assert!(
        day(&rec["expected"]).is_some() && rec["expected"] == rec["value"],
        "oracle: `{}`: {key} did not record a matching YYYY-MM-DD pair: {} / {}",
        st.id,
        rec["expected"],
        rec["value"]
    );
    let today = if perturb_on() {
        today + chrono::Duration::days(1)
    } else {
        today
    };
    let got = chrono::NaiveDate::parse_from_str(text, "%Y-%m-%d").ok();
    if got == Some(today) && text.len() == 10 {
        st.tally.checks += 1;
    } else {
        let id = st.id.clone();
        drop(guard);
        panic!("oracle: date mismatch in `{id}` at {key}: expected {today}, got {text:?}");
    }
}

/// Rails' `assert_not_nil` on a random value (a secure token, D219). Rails records it as
/// volatile, so `check` would skip it; here the port's own value must be present, the recorded
/// row must be a `refute_nil`, and perturbed the requirement flips.
///
/// # Panics
/// When the recorded assertion is not a `refute_nil`, or the value is absent.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[track_caller]
pub fn check_random_set(key: &str, actual: Option<&str>) {
    let mut guard = lock(&STATE);
    let st = guard
        .as_mut()
        .unwrap_or_else(|| panic!("oracle: no test in progress; create a `Cx` first"));
    let rec = lookup(st, key, false);
    assert!(
        rec["kind"].as_str() == Some("refute_nil"),
        "oracle: `{}`: {key} is a {} in Rails, not a refute_nil",
        st.id,
        rec["kind"]
    );
    let held = actual.is_some_and(|v| !v.is_empty());
    let held = if perturb_on() { !held } else { held };
    if held {
        st.tally.checks += 1;
    } else {
        let id = st.id.clone();
        drop(guard);
        panic!("oracle: random value not set in `{id}` at {key}: {actual:?}");
    }
}

/// Rails' `assert_not_equal` between two random values (a regenerated secure token, D219):
/// recorded volatile, so `check` would skip it. The recorded row must be a `refute_equal`; the
/// port's two values must differ, and perturbed they must be equal.
///
/// # Panics
/// When the recorded assertion is not a `refute_equal`, or the values relate the wrong way.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[track_caller]
pub fn check_random_differs(key: &str, a: &str, b: &str) {
    let mut guard = lock(&STATE);
    let st = guard
        .as_mut()
        .unwrap_or_else(|| panic!("oracle: no test in progress; create a `Cx` first"));
    let rec = lookup(st, key, false);
    assert!(
        rec["kind"].as_str() == Some("refute_equal"),
        "oracle: `{}`: {key} is a {} in Rails, not a refute_equal",
        st.id,
        rec["kind"]
    );
    let held = a != b;
    let held = if perturb_on() { !held } else { held };
    if held {
        st.tally.checks += 1;
    } else {
        let id = st.id.clone();
        drop(guard);
        panic!("oracle: random values relate the wrong way in `{id}` at {key}: {a} / {b}");
    }
}

/// A text assertion (`assert_match` / `assert_no_match`): Rails' own text is in Rails'
/// dialect (`t.string "x", default: "y"`), loco-orm's dump is in the migration DSL, so
/// the port states what the Rails regexp means for loco-orm's text as `pattern` (a
/// `regex` crate expression). The oracle supplies the polarity and whether Rails'
/// assertion held: `assert_match` wants the dump to match, `refute_match` wants it not
/// to. Perturbed, the polarity flips, so a pattern that proves nothing fails.
///
/// # Panics
/// When the recorded assertion is not a match assertion, or the dump disagrees.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[track_caller]
pub fn check_match(key: &str, text: &str, pattern: &str) {
    let mut guard = lock(&STATE);
    let st = guard
        .as_mut()
        .unwrap_or_else(|| panic!("oracle: no test in progress; create a `Cx` first"));
    let a = lookup(st, key, false);
    let kind = a["kind"].as_str().unwrap_or("").to_owned();
    assert!(
        matches!(
            kind.as_str(),
            "assert_match"
                | "refute_match"
                | "assert_includes"
                | "refute_includes"
                | "assert_queries_match"
        ),
        "oracle: `{}`: {key} is a {kind} in Rails, not a match assertion",
        st.id
    );
    if a["passed"] == Value::Bool(false) || a["opaque"] == Value::Bool(true) {
        return skip(st, key, "the Rails assertion itself failed");
    }
    let re = regex::RegexBuilder::new(pattern)
        .multi_line(true)
        .build()
        .unwrap_or_else(|e| panic!("oracle: bad pattern {pattern:?}: {e}"));
    let mut want = !kind.starts_with("refute");
    if perturb_on() {
        want = !want;
    }
    let got = re.is_match(text);
    if got == want {
        st.tally.checks += 1;
    } else {
        let id = st.id.clone();
        drop(guard);
        panic!(
            "oracle: match mismatch in `{id}` at {key} ({kind}): Rails recorded a {kind}, \
             but /{pattern}/ {} the dump:\n{text}",
            if got { "matches" } else { "does not match" }
        );
    }
}

/// Rails' `assert_equal expected, actual` where both sides come from a clock reading
/// (`Time.now`): the trace marks them volatile, so `check` skips. The recorded instant is still
/// in the trace: it is handed to `produce`, which builds the same instant and returns the text
/// loco-orm writes for it; that text is compared with the recorded `value` on its own key.
///
/// Perturbed, the recorded value is corrupted, so a port that quotes the wrong text fails.
///
/// # Panics
/// When the recorded row is not a passing `assert_equal` of texts, or the produced text differs.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[track_caller]
pub fn check_quoted_instant(key: &str, produce: impl FnOnce(&str) -> String) {
    let mut guard = lock(&STATE);
    let st = guard
        .as_mut()
        .unwrap_or_else(|| panic!("oracle: no test in progress; create a `Cx` first"));
    let rec = lookup(st, key, false);
    let recorded = rec["value"].as_str().map(str::to_owned);
    assert!(
        rec["kind"].as_str() == Some("assert_equal")
            && rec["passed"] != Value::Bool(false)
            && recorded.is_some(),
        "oracle: `{}`: {key} is not a passing assert_equal of a text",
        st.id
    );
    let recorded = recorded.unwrap_or_default();
    let got = produce(&recorded);
    let want = if perturb_on() {
        format!("{recorded} PERTURBED")
    } else {
        recorded
    };
    if got == want {
        st.tally.checks += 1;
    } else {
        let id = st.id.clone();
        drop(guard);
        panic!(
            "oracle: quoted instant differs in `{id}` at {key}: Rails {want:?}, loco-orm {got:?}"
        );
    }
}

/// Rails' `assert_equal expected, actual` where only the `actual` side is an object Rails could
/// record as opaque (`InspectionMask`, whose `==` is the text it stands for): `check` skips it.
///
/// The recorded `expected` is stable text; the port's `actual` text must equal it. Perturbed, the
/// expected text is corrupted, so a port that shows the unfiltered value fails.
///
/// # Panics
/// When the recorded row is not a passing `assert_equal` with a text `expected`, or the texts differ.
#[track_caller]
pub fn check_equals_recorded_expected(key: &str, actual: &str) {
    let mut guard = lock(&STATE);
    let st = guard
        .as_mut()
        .unwrap_or_else(|| panic!("oracle: no test in progress; create a `Cx` first"));
    let rec = lookup(st, key, false);
    let want = rec["expected"].as_str().map(str::to_owned);
    assert!(
        rec["kind"].as_str() == Some("assert_equal")
            && rec["passed"] != Value::Bool(false)
            && want.is_some(),
        "oracle: `{}`: {key} is not a passing assert_equal with a text expected value",
        st.id
    );
    let want = want.unwrap_or_default();
    let want = if perturb_on() {
        format!("{want} PERTURBED")
    } else {
        want
    };
    if want == actual {
        st.tally.checks += 1;
    } else {
        let id = st.id.clone();
        drop(guard);
        panic!("oracle: value differs in `{id}` at {key}: Rails expected {want:?}, got {actual:?}");
    }
}

/// Rails' `assert_equal configured_database, connection.current_database`: both sides are the name of the
/// database the run connected to (it differs per run, so the recorded text cannot be compared). Rails must
/// have passed the assertion; the port's `actual` must equal the database its own connection is configured
/// for. Perturbed, the expected name is corrupted.
///
/// # Panics
/// When the recorded row is not a passing `assert_equal`, or `actual` is not `configured`.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[track_caller]
pub fn check_equals_configured(key: &str, actual: &str, configured: &str) {
    let mut guard = lock(&STATE);
    let st = guard
        .as_mut()
        .unwrap_or_else(|| panic!("oracle: no test in progress; create a `Cx` first"));
    let rec = lookup(st, key, false);
    assert!(
        rec["kind"].as_str() == Some("assert_equal") && rec["passed"] != Value::Bool(false),
        "oracle: `{}`: {key} is not a passing assert_equal",
        st.id
    );
    let want = if perturb_on() {
        format!("{configured} PERTURBED")
    } else {
        configured.to_owned()
    };
    if want == actual {
        st.tally.checks += 1;
    } else {
        let id = st.id.clone();
        drop(guard);
        panic!("oracle: value differs in `{id}` at {key}: configured {want:?}, got {actual:?}");
    }
}

/// Rails' `assert_equal a, b` where both sides are run-specific (a digest of a temporary file): Rails must have
/// passed, and the port's two values must be equal. Perturbed, the pair is made to differ.
///
/// # Panics
/// When the recorded row is not a passing `assert_equal`, or the two values differ.
#[track_caller]
pub fn check_pair_equal<T: PartialEq + std::fmt::Debug>(key: &str, a: &T, b: &T) {
    let mut guard = lock(&STATE);
    let st = guard
        .as_mut()
        .unwrap_or_else(|| panic!("oracle: no test in progress; create a `Cx` first"));
    let rec = lookup(st, key, false);
    assert!(
        rec["kind"].as_str() == Some("assert_equal") && rec["passed"] != Value::Bool(false),
        "oracle: `{}`: {key} is not a passing assert_equal",
        st.id
    );
    let equal = (a == b) != perturb_on();
    if equal {
        st.tally.checks += 1;
    } else {
        let id = st.id.clone();
        drop(guard);
        panic!("oracle: values differ in `{id}` at {key}: {a:?} against {b:?}");
    }
}

/// [`check_equals_recorded_expected`] where some attributes of the recorded record text are the
/// instants of the recording run (`created_at: "2026-.."`): the values of the `volatile` attributes
/// are replaced by `~` on both sides before the texts are compared, everything else must be equal.
///
/// # Panics
/// When the recorded row is not a passing `assert_equal` with a text `expected`, or the texts differ.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[track_caller]
pub fn check_equals_recorded_expected_masked(key: &str, actual: &str, volatile: &[&str]) {
    let mask = |text: &str| {
        volatile.iter().fold(text.to_owned(), |t, name| {
            regex::Regex::new(&format!(r#"{}: "[^"]*""#, regex::escape(name))).map_or_else(
                |_| t.clone(),
                |re| {
                    re.replace_all(&t, format!("{name}: \"~\"").as_str())
                        .into_owned()
                },
            )
        })
    };
    let mut guard = lock(&STATE);
    let st = guard
        .as_mut()
        .unwrap_or_else(|| panic!("oracle: no test in progress; create a `Cx` first"));
    let rec = lookup(st, key, false);
    let want = rec["expected"].as_str().map(str::to_owned);
    assert!(
        rec["kind"].as_str() == Some("assert_equal")
            && rec["passed"] != Value::Bool(false)
            && want.is_some(),
        "oracle: `{}`: {key} is not a passing assert_equal with a text expected value",
        st.id
    );
    let want = mask(&want.unwrap_or_default());
    let want = if perturb_on() {
        format!("{want} PERTURBED")
    } else {
        want
    };
    let got = mask(actual);
    if want == got {
        st.tally.checks += 1;
    } else {
        let id = st.id.clone();
        drop(guard);
        panic!("oracle: value differs in `{id}` at {key}: Rails expected {want:?}, got {got:?}");
    }
}

/// `assert_nothing_raised { .. }` whose block value Rails could only record as opaque (an
/// `IndexDefinition`): `check` skips it. The recorded row must be a passing
/// `assert_nothing_raised` and `held` (the step returned `Ok`) must be true. Perturbed, the
/// requirement flips.
///
/// # Panics
/// When the recorded assertion is another kind, or `held` is not what Rails asserted.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[track_caller]
pub fn check_holds(key: &str, held: bool) {
    let mut guard = lock(&STATE);
    let st = guard
        .as_mut()
        .unwrap_or_else(|| panic!("oracle: no test in progress; create a `Cx` first"));
    let rec = lookup(st, key, false);
    let kind = rec["kind"].as_str().unwrap_or("").to_owned();
    assert!(
        kind == "assert_nothing_raised",
        "oracle: `{}`: {key} is a {kind} in Rails, not an assert_nothing_raised",
        st.id
    );
    let want = true;
    assert!(
        rec["passed"] != Value::Bool(false),
        "oracle: `{}`: {key}: the Rails assertion itself failed",
        st.id
    );
    let ok = held == want;
    let ok = if perturb_on() { !ok } else { ok };
    if ok {
        st.tally.hold(key, &rec);
    } else {
        let id = st.id.clone();
        drop(guard);
        panic!("oracle: `{id}` at {key}: Rails asserted {kind}, the port held {held}");
    }
}

/// `assert_raises` of a Rails exception raised on the Rust side as something that is not a
/// `loco_orm::Error` (the `ActiveRecord::Encryption::Errors::*` family, `crypto::EncryptionError`):
/// the recorded row must be a passing `assert_raises` of `class`, and `got` is the label of the
/// error the port saw (`None` when the call succeeded); the class must map (`oracle/mappings.toml`,
/// D1949) to that label. Perturbed, the requirement flips (D2119).
///
/// # Panics
/// When the recorded exception is another class, the class is unmapped, or `got` is not its label.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[track_caller]
pub fn check_raised(key: &str, class: &str, got: Option<&str>) {
    let mut guard = lock(&STATE);
    let st = guard
        .as_mut()
        .unwrap_or_else(|| panic!("oracle: no test in progress; create a `Cx` first"));
    let rec = lookup(st, key, false);
    let kind = rec["kind"].as_str().unwrap_or("").to_owned();
    let recorded = rec["value"]["__exception"]
        .as_str()
        .unwrap_or("")
        .to_owned();
    assert!(
        kind == "assert_raises" && recorded == class,
        "oracle: `{}`: {key} recorded {kind} {recorded:?}, the port raises {class:?}",
        st.id
    );
    let Some(want) = exceptions().get(class).cloned() else {
        let id = st.id.clone();
        drop(guard);
        panic!("oracle: `{id}` at {key}: Rails raised {class}, which oracle/mappings.toml does not map");
    };
    let held = got.is_some_and(|g| want.iter().any(|w| w == g));
    let ok = if perturb_on() { !held } else { held };
    if ok {
        st.tally.checks += 1;
    } else {
        let id = st.id.clone();
        drop(guard);
        panic!("oracle: `{id}` at {key}: Rails raised {class} ({want:?}), the port saw {got:?}");
    }
}

/// A Rails assertion the port cannot ask, because no Rust value could answer it with no: `why` says
/// what stands in its way. It is no check, so a test needs others; the report lists it (D3947).
///
/// # Panics
/// When the recorded assertion is not one of `kinds`.
#[track_caller]
pub fn unchecked(key: &str, kinds: &[&str], why: &str) {
    let mut guard = lock(&STATE);
    let st = guard
        .as_mut()
        .unwrap_or_else(|| panic!("oracle: no test in progress; create a `Cx` first"));
    leave_out(st, key, kinds, why);
}

#[track_caller]
fn leave_out(st: &mut State, key: &str, kinds: &[&str], why: &str) {
    let kind = lookup(st, key, false)["kind"].clone();
    assert!(
        kinds.iter().any(|k| kind == **k),
        "oracle: `{}`: {key} is a {kind} in Rails, not one of {kinds:?}",
        st.id
    );
    st.tally
        .unchecked
        .push(json!({ "key": key, "kind": kind, "why": why }));
}

/// An error's message that starts as Rails' does and goes on in its own words (the remedy is a call in Rust, or the model is
/// named): the first sentence Rails recorded must begin `message` (D5057). The recorded value is the text, or an exception.
///
/// # Panics
/// When no text is recorded at `key`, or `message` begins otherwise.
#[track_caller]
pub fn check_sentence(key: &str, message: &str) {
    let mut guard = lock(&STATE);
    let st = guard
        .as_mut()
        .unwrap_or_else(|| panic!("oracle: no test in progress; create a `Cx` first"));
    let rec = lookup(st, key, false);
    let id = st.id.clone();
    let value = &rec["value"];
    let recorded = value.as_str().or_else(|| value["message"].as_str());
    let recorded = recorded.map(str::trim).filter(|text| !text.is_empty());
    let recorded =
        recorded.unwrap_or_else(|| panic!("oracle: `{id}`: {key} records no message: {rec}"));
    let mut sentence = recorded
        .split_once(". ")
        .map_or(recorded, |(first, _)| first);
    sentence = sentence.trim_end_matches('.');
    let sentence = if perturb_on() {
        format!("{sentence} perturbed")
    } else {
        sentence.to_owned()
    };
    if message.starts_with(&sentence) {
        st.tally.checks += 1;
        return;
    }
    drop(guard);
    panic!(
        "oracle: `{id}` at {key}: Rails' message begins {sentence:?}, loco-orm's is {message:?}"
    );
}

/// Check the keys of the Hash held in the instance variable `ivar` of the recorded object: Rails'
/// other parts of it (the class of each type) are checked by the assertions made for them.
///
/// # Panics
/// When the keys differ, or the recorded value has no such variable.
#[track_caller]
pub fn check_ivar_keys(key: &str, ivar: &str, actual: &[&str]) {
    let mut guard = lock(&STATE);
    let st = guard
        .as_mut()
        .unwrap_or_else(|| panic!("oracle: no test in progress; create a `Cx` first"));
    let rec = lookup(st, key, false);
    let id = st.id.clone();
    let held = rec["value"]["ivars"][ivar].as_object();
    let held = held.unwrap_or_else(|| panic!("oracle: `{id}`: {key} records no {ivar}: {rec}"));
    let mut names: Vec<&str> = held.keys().map(String::as_str).collect();
    if perturb_on() {
        names.push("perturbed");
    }
    names.sort_unstable();
    let mut own = actual.to_vec();
    own.sort_unstable();
    if own == names {
        st.tally.checks += 1;
        return;
    }
    drop(guard);
    panic!("oracle: value mismatch in `{id}` at {key}: Rails recorded {names:?}, loco-orm produced {own:?}");
}

/// Whether the attributes `row` has are those of the record `recorded`, as far as Rails recorded them: a port's model may
/// declare fewer columns than the table has. At least one must be known to both.
fn same_row(recorded: &Value, row: &Value) -> bool {
    let (Some(recorded), Some(own)) = (
        recorded["attributes"].as_object(),
        row["attributes"].as_object(),
    ) else {
        return false;
    };
    let mut known = own
        .iter()
        .filter(|(name, _)| recorded.contains_key(*name))
        .peekable();
    known.peek().is_some()
        && known.all(|(name, value)| compare(&recorded[name], value, name).is_ok())
}

/// The record Rails read at `key`, or its nil, against the row the port read (as [`crate::ser::record`] writes it). The
/// columns compared are those of the port's row.
///
/// # Panics
/// When the trace holds neither a record nor nil there, or the row is another.
#[track_caller]
pub fn check_row(key: &str, row: Option<&Value>) {
    let mut guard = lock(&STATE);
    let st = guard
        .as_mut()
        .unwrap_or_else(|| panic!("oracle: no test in progress; create a `Cx` first"));
    let mut rec = lookup(st, key, false);
    let id = st.id.clone();
    for path in rec["volatile_paths"].as_array().cloned().iter().flatten() {
        if let Some(path) = path.as_str() {
            mask(&mut rec, path);
        }
    }
    let recorded = rec["value"].clone();
    assert!(
        rec["passed"] == true && (recorded.is_null() || recorded["attributes"].is_object()),
        "oracle: `{id}`: {key} records no row: {rec}"
    );
    let same = match row {
        Some(row) => same_row(&recorded, row),
        None => recorded.is_null(),
    };
    if same != perturb_on() {
        st.tally.checks += 1;
        return;
    }
    drop(guard);
    panic!(
        "oracle: `{id}` at {key}: another row\n--- Rails recorded\n{}\n+++ loco-orm read\n{}",
        pretty(&recorded),
        pretty(&json!(row))
    );
}

/// `assert_not_includes collection, record`: the record Rails recorded is none of `records` (see [`check_member`]).
///
/// # Panics
/// When the recorded assertion is another kind or failed in Rails, or one of `records` is the record.
#[track_caller]
pub fn check_not_member(key: &str, records: &[Value]) {
    let mut guard = lock(&STATE);
    let st = guard
        .as_mut()
        .unwrap_or_else(|| panic!("oracle: no test in progress; create a `Cx` first"));
    let rec = lookup(st, key, false);
    let id = st.id.clone();
    let recorded = rec["expected"].clone();
    assert!(
        rec["kind"] == "refute_includes"
            && rec["passed"] == true
            && recorded["attributes"].is_object(),
        "oracle: `{id}`: {key} records no record kept out of a collection: {rec}"
    );
    let found = records.iter().any(|record| same_row(&recorded, record));
    if found == perturb_on() {
        st.tally.checks += 1;
        return;
    }
    drop(guard);
    panic!(
        "oracle: `{id}` at {key}: the collection holds the record Rails' does not\n{}",
        pretty(&recorded)
    );
}

/// `assert_includes collection, record`: the record Rails recorded must be one of `records` (each as
/// [`crate::ser::record`] writes it). A port's model may declare fewer columns than the table has, so the
/// columns compared are those of the port's record, and it must have at least one that Rails recorded.
///
/// # Panics
/// When the recorded assertion is another kind or failed in Rails, or no record of `records` is it.
#[track_caller]
pub fn check_member(key: &str, records: &[Value]) {
    let mut guard = lock(&STATE);
    let st = guard
        .as_mut()
        .unwrap_or_else(|| panic!("oracle: no test in progress; create a `Cx` first"));
    let mut rec = lookup(st, key, false);
    let paths = rec["volatile_paths"].as_array().cloned();
    for p in paths.iter().flatten().filter_map(Value::as_str) {
        mask(&mut rec, p);
    }
    let recorded = &rec["expected"]["attributes"];
    let id = st.id.clone();
    let ok = rec["kind"] == "assert_includes" && rec["passed"] == true && recorded.is_object();
    assert!(
        ok,
        "oracle: `{id}`: {key} records no member of a collection: {rec}"
    );
    let mut recorded = recorded.clone();
    if perturb_on() {
        for value in recorded
            .as_object_mut()
            .into_iter()
            .flat_map(|own| own.values_mut())
        {
            *value = perturb(value);
        }
    }
    let is_it = |record: &Value| {
        let Some(own) = record["attributes"].as_object() else {
            return false;
        };
        let known = own.iter().filter(|(name, _)| recorded.get(name).is_some());
        let mut known = known.peekable();
        known.peek().is_some()
            && known.all(|(name, value)| compare(&recorded[name], value, name).is_ok())
    };
    if records.iter().any(is_it) {
        st.tally.checks += 1;
        return;
    }
    drop(guard);
    panic!(
        "oracle: `{id}` at {key}: the recorded member is not in the collection\n--- Rails recorded\n{}\n+++ loco-orm holds\n{}",
        pretty(&recorded),
        pretty(&json!(records))
    );
}

/// A passing Rails assertion whose compared values Rails could only record as opaque or volatile
/// (an `ActiveRecord::Encryption::Message`, random ciphertext): `check` would skip it. The recorded
/// row must be a passing assertion of one of `kinds` and the port's own comparison `held`; perturbed,
/// the requirement flips, so a port that cannot fail is hollow (D2119).
///
/// # Panics
/// When the recorded assertion is another kind, failed in Rails, or `held` is not true.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[track_caller]
pub fn check_held(key: &str, kinds: &[&str], held: bool) {
    let mut guard = lock(&STATE);
    let st = guard
        .as_mut()
        .unwrap_or_else(|| panic!("oracle: no test in progress; create a `Cx` first"));
    let rec = lookup(st, key, false);
    let kind = rec["kind"].as_str().unwrap_or("").to_owned();
    assert!(
        kinds.contains(&kind.as_str()),
        "oracle: `{}`: {key} is a {kind} in Rails, not one of {kinds:?}",
        st.id
    );
    assert!(
        rec["passed"] != Value::Bool(false),
        "oracle: `{}`: {key}: the Rails assertion itself failed",
        st.id
    );
    let ok = if perturb_on() { !held } else { held };
    if ok {
        st.tally.hold(key, &rec);
    } else {
        let id = st.id.clone();
        drop(guard);
        panic!("oracle: `{id}` at {key}: Rails asserted {kind}, the port held {held}");
    }
}

/// An `assert`, `assert_equal`, `assert_empty` or `refute_nil` whose recorded operands are random ids (volatile,
/// so `check` would skip them): the recorded assertion must have passed, and the port's own
/// equivalent statement, `held`, must be true. Perturbed, the requirement flips.
///
/// # Panics
/// When the recorded assertion is another kind or failed in Rails, or `held` is false.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[track_caller]
pub fn check_passes(key: &str, held: bool) {
    let mut guard = lock(&STATE);
    let st = guard
        .as_mut()
        .unwrap_or_else(|| panic!("oracle: no test in progress; create a `Cx` first"));
    let rec = lookup(st, key, false);
    let kind = rec["kind"].as_str().unwrap_or("").to_owned();
    assert!(
        matches!(
            kind.as_str(),
            "assert"
                | "assert_equal"
                | "assert_empty"
                | "refute_nil"
                | "assert_nil"
                | "assert_same"
                | "refute_same"
                | "assert_predicate"
                | "assert_instance_of"
                | "assert_kind_of"
                | "refute_predicate"
        ),
        "oracle: `{}`: {key} is a {kind} in Rails, not an assert/assert_equal/assert_empty/refute_nil/assert_same/refute_same",
        st.id
    );
    assert!(
        rec["passed"] != Value::Bool(false),
        "oracle: `{}`: {key}: the Rails assertion itself failed",
        st.id
    );
    let ok = if perturb_on() { !held } else { held };
    if ok {
        st.tally.hold(key, &rec);
    } else {
        let id = st.id.clone();
        drop(guard);
        panic!("oracle: `{id}` at {key}: Rails asserted {kind}, the port held {held}");
    }
}

/// A test whose Rails body asserts nothing (`with_raw_connection { .. }` must simply not raise): Rails recorded the
/// outcome `pass`, and the port must have run to its end (`completed`). Perturbed, the requirement flips.
///
/// # Panics
/// When Rails did not pass the test on this dialect, or the port did not complete.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[track_caller]
pub fn check_completes(completed: bool) {
    let mut guard = lock(&STATE);
    let st = guard
        .as_mut()
        .unwrap_or_else(|| panic!("oracle: no test in progress; create a `Cx` first"));
    let outcome = recorded_on(&st.id, st.dialect).unwrap_or_default();
    let ok = outcome == "pass" && completed;
    let ok = if perturb_on() { !ok } else { ok };
    if ok {
        st.tally
            .hold("", &json!({ "kind": "assert_nothing_raised" }));
    } else {
        let id = st.id.clone();
        drop(guard);
        panic!("oracle: `{id}`: Rails outcome `{outcome}`, the port completed: {completed}");
    }
}

/// `value` must equal what Rails recorded at `key`.
///
/// # Panics
/// On a mismatch, with both values and the first differing path.
#[track_caller]
pub fn check<T: Ser + ?Sized>(key: &str, value: &T) {
    verify(key, &value.ser(), "value");
}

/// Like [`check`] for a relation of records created by the test itself, whose `id_attr` value
/// is the state of a database sequence (Rails records the id the sequence had reached, which
/// depends on the tests that ran before, and does not flag it volatile). Every other attribute
/// compares; the id is masked on both sides.
///
/// # Panics
/// On a mismatch, with both values and the first differing path.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[track_caller]
pub fn check_sequence_ids<T: Ser + ?Sized>(key: &str, value: &T, id_attr: &str) {
    verify_masked(key, &value.ser(), "value", false, Some(id_attr));
}

/// Like [`check`] for a collection the database returns in no particular order (the
/// keys of a grouped calculation): both sides are compared as sets of elements.
///
/// # Panics
/// On a mismatch, with both values and the first differing path.
#[track_caller]
pub fn check_unordered<T: Ser + ?Sized>(key: &str, value: &T) {
    verify_as(key, &value.ser(), "value", true);
}

/// Rails' `assert_async_equal expected, promise`: it records two assertions on its line, that the call answered an
/// `ActiveRecord::Promise`, then the value. `started` is what the `*_async` call returned.
///
/// # Panics
/// When the query did not start in the background, or on a mismatch, with both values.
pub async fn check_async<T: Ser>(key: &str, started: loco_orm::Result<loco_orm::Loading<'_, T>>) {
    let promise = started.unwrap_or_else(|e| panic!("oracle: {key}: the call failed: {e}"));
    check(key, &promise.is_async());
    check(key, &promise.wait().await);
}

/// `result` is the failure of a `loco_orm::query_assertions::check_*` call: Rails' `assert_raises(Minitest::Assertion)`
/// (`oracle/mappings.toml` maps it to the label `failed`, D1957). The message is compared by [`check_match`].
///
/// # Panics
/// When `result` is `Ok` (the assertion held), or Rails raised something else at `key`.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[track_caller]
pub fn check_failed<T: std::fmt::Debug>(key: &str, result: &Result<T, String>) {
    let actual = match result {
        Err(message) => json!({ "__exception": "failed", "message": message }),
        Ok(v) => json!({ "__ok": format!("{v:?}") }),
    };
    verify(key, &actual, "error");
}

/// `result` must be the error Rails raised at `key` (mapped through
/// `oracle/mappings.toml`).
///
/// # Panics
/// When `result` is `Ok`, or a different error.
#[track_caller]
pub fn check_err<T: std::fmt::Debug>(key: &str, result: &loco_orm::Result<T>) {
    let actual = match result {
        Err(e) => crate::ser::error_value(e),
        Ok(v) => json!({ "__ok": format!("{v:?}") }),
    };
    verify(key, &actual, "error");
}

/// Anything [`check_errors`] can read: a list of failures, or what `validate()` returned.
pub trait Failures {
    /// The failures in order: attribute, type, message.
    fn failures(&self) -> Vec<Value>;
}

impl Failures for loco_orm::error::ValidationErrors {
    fn failures(&self) -> Vec<Value> {
        self.details()
            .map(|(attribute, kind, message)| failure(attribute, kind.code(), message))
            .collect()
    }
}

impl<T> Failures for Result<T, loco_orm::error::ValidationErrors> {
    fn failures(&self) -> Vec<Value> {
        self.as_ref()
            .err()
            .map(Failures::failures)
            .unwrap_or_default()
    }
}

fn failure(attribute: &str, kind: &str, message: &str) -> Value {
    json!({ "attribute": attribute, "type": kind, "message": message })
}

/// The failures an assertion record holds: its `errors` (the asserted value was an
/// `ActiveModel::Errors`), else those of the last validation run for it. `None` when neither
/// was recorded.
fn recorded_failures(a: &Value) -> Option<Value> {
    let mut a = a.clone();
    let paths = a["volatile_paths"].as_array().cloned().unwrap_or_default();
    for p in paths.iter().filter_map(Value::as_str) {
        if p.starts_with("errors") || p.starts_with("validations") {
            mask(&mut a, p);
        }
    }
    let list = match a.get("errors") {
        Some(e) => e.clone(),
        None => a["validations"].as_array()?.last()?["errors"].clone(),
    };
    let Value::Array(items) = list else {
        return Some(list); // masked as a whole
    };
    Some(
        items
            .iter()
            .map(|e| {
                let mut e = e.clone();
                if let Some(o) = e.as_object_mut() {
                    o.remove("full_message");
                    // A symbol is Rails' error type; a text is a message of the caller's own
                    // (`errors.add(:name, "is odd")`), loco-orm's `ErrorKind::Custom`.
                    let kind = match o.get("type") {
                        Some(Value::String(_)) => Some(json!("custom")),
                        Some(t) => t.get("__sym").cloned(),
                        None => None,
                    };
                    if let Some(kind) = kind {
                        o.insert("type".into(), kind);
                    }
                }
                e
            })
            .collect(),
    )
}

/// The failures must be those Rails held at `key`.
///
/// They are compared by attribute, type and message, in order, with the
/// `ActiveModel::Errors` the assertion looked at, or the result of the `valid?` it called (an
/// empty list when the record was valid). It does not advance the occurrence that [`check`]
/// counts, so both can name the same line: call it before `check`, or write `#n`.
///
/// # Panics
/// When no failures are recorded at `key`, or on a mismatch, with both lists.
#[track_caller]
pub fn check_errors(key: &str, errors: &impl Failures) {
    let mut guard = lock(&STATE);
    let st = guard
        .as_mut()
        .unwrap_or_else(|| panic!("oracle: no test in progress; create a `Cx` first"));
    let seen = st.seen.clone();
    let a = lookup(st, key, false);
    st.seen = seen;
    let expected = recorded_failures(&a).unwrap_or_else(|| {
        panic!(
            "oracle: `{}`: no validation errors are recorded at {key} in {}",
            st.id,
            st.file.display()
        )
    });
    let expected = if perturb_on() {
        perturb(&expected)
    } else {
        expected
    };
    let actual = Value::Array(errors.failures());
    match compare(&expected, &actual, "") {
        Ok(()) => st.tally.checks += 1,
        Err(at) => {
            let id = st.id.clone();
            drop(guard);
            panic!(
                "oracle: errors mismatch in `{id}` at {key}, first difference at {at}\n\
                 --- Rails recorded\n{}\n+++ loco-orm produced\n{}",
                pretty(&expected),
                pretty(&actual)
            );
        }
    }
}

/// An Arel `assert_raises`: the trace's `raises` list records the exception class and message Rails raised at `key`
/// (a line, `#n` for a repeat). `result` must be an error whose label is one the class maps to
/// (`oracle/mappings.toml`) and whose message is Rails'. Perturbed, the requirement flips.
///
/// # Panics
/// When nothing is recorded at `key`, the class is unmapped, or the port's error differs.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[track_caller]
pub fn check_raises<T: std::fmt::Debug>(key: &str, result: &loco_orm::Result<T>) {
    let mut guard = lock(&STATE);
    let st = guard
        .as_mut()
        .unwrap_or_else(|| panic!("oracle: no test in progress; create a `Cx` first"));
    assert!(
        st.arel,
        "oracle: `{}`: `check_raises` reads Arel traces; use check_err",
        st.id
    );
    let Key { line, occ, inner } = parse_key(key);
    assert!(
        inner.is_none(),
        "oracle: `{}`: key {key} cannot be nested",
        st.id
    );
    let counter = st.seen.entry((line + 1_000_000, true)).or_insert(0);
    let occ = occ.unwrap_or(*counter);
    *counter = occ + 1;
    let list = st.trace["raises"].as_array().map_or(&[][..], Vec::as_slice);
    let rec = list
        .iter()
        .filter(|r| r["line"].as_u64() == Some(line) || r["at"].as_u64() == Some(line))
        .nth(occ)
        .cloned()
        .unwrap_or_else(|| {
            panic!(
                "oracle: `{}`: nothing raised is recorded at key {key} (occurrence {occ}) in {}",
                st.id,
                st.file.display()
            )
        });
    let class = rec["error"].as_str().unwrap_or("").to_owned();
    let message = rec["message"].as_str().unwrap_or("").to_owned();
    let Some(want) = exceptions().get(&class).cloned() else {
        let id = st.id.clone();
        drop(guard);
        panic!("oracle: `{id}` at {key}: Rails raised {class}, which oracle/mappings.toml does not map");
    };
    let held = result.as_ref().err().is_some_and(|e| {
        let text = e.to_string();
        // `Display` leads with the label (`configuration: ..`); the message is what follows.
        let bare = text
            .strip_prefix(&format!("{}: ", e.label()))
            .unwrap_or(&text);
        want.iter().any(|w| *w == e.label()) && bare == message
    });
    let ok = if perturb_on() { !held } else { held };
    if ok {
        st.tally.checks += 1;
    } else {
        let id = st.id.clone();
        let got = match result {
            Ok(v) => format!("Ok({v:?})"),
            Err(e) => format!("{} {:?}", e.label(), e.to_string()),
        };
        drop(guard);
        panic!(
            "oracle: `{id}` at {key}: Rails raised {class} {message:?} (maps to {want:?}), the port produced {got}"
        );
    }
}

/// `sql` (from [`crate::sql::capture`]) must match the SQL Rails recorded at `key`.
///
/// It matches when identical after normalisation, as a contained Arel fragment, or
/// through an entry of `manifest/sql-equivalences.toml` or `manifest/sql-equivalences.d/*.toml` whose reason holds (§5.4).
///
/// # Panics
/// On a mismatch, with both statements normalised.
#[track_caller]
#[allow(
    clippy::too_many_lines,
    reason = "one linear match ladder over the equivalence kinds"
)]
pub fn check_sql(key: &str, sql: &Sql) {
    check_sql_as(key, sql, false, Part::All, false);
}

/// `sql` must match the SQL the Arel visitor the test itself built (`Arel::Visitors::PostgreSQL` in
/// `postgres_test.rb`, which needs no PostgreSQL server) compiled at `key`, on every dialect's run: the port renders
/// on that visitor's dialect.
///
/// # Panics
/// On a mismatch, with both statements normalised.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[track_caller]
pub fn check_sql_own(key: &str, sql: &Sql) {
    check_sql_rec(key, sql, false, Part::All, false, NodeSource::CompileOwn);
}

/// `sql` must match the whole compiled SQL Rails recorded for the Arel node (or manager) an assertion at `key`
/// compares or inspects (`observed: node_sql`): a node-equality, `chains` or state-reader row of the Arel suite.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
pub fn check_node_sql(key: &str, sql: &Sql) {
    check_sql_rec(key, sql, false, Part::All, false, NodeSource::Assertion);
}

/// `sql` must match the whole compiled SQL Rails recorded for the `idx`-th object the test built (`subjects`, in
/// creation order: tables, attributes, managers, compiled as they stand at the end of the test).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
pub fn check_subject_sql(idx: usize, sql: &Sql) {
    check_sql_rec(
        &format!("S{idx}"),
        sql,
        false,
        Part::All,
        false,
        NodeSource::Subject(idx),
    );
}

/// Where `check_sql_rec` reads the recorded SQL from.
#[derive(Clone, Copy)]
enum NodeSource {
    /// A `compiles` entry read at the visitor the test itself used (`own`), whatever the run's dialect.
    CompileOwn,
    /// A `compiles` entry (`check_sql`).
    Compile,
    /// The node an assertion records.
    Assertion,
    /// The `idx`-th of the test's `subjects`.
    Subject(usize),
}

/// Like [`check_sql`], for a statement whose recorded text holds an instant Rails took
/// from the wall clock (`Time.now`, `DateTime.now`). Such a trace is marked volatile and
/// `check_sql` skips it. The pinned trace still records one definite instant, so the port
/// binds exactly that instant and the whole statement is compared, the bound value
/// against the recorded literal included (D73), as for `Date.today`. Re-recording
/// the trace changes the instant and fails the check, which `TRACES.sha256` guards anyway.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
pub fn check_sql_pinned(key: &str, sql: &Sql) {
    check_sql_as(key, sql, false, Part::All, true);
}

/// Like [`check_sql`], but only the last `sql.statements.len()` statements Rails recorded
/// are compared: for an assertion whose window also holds setup statements (the finds a
/// fixture accessor sends) before the statement under test.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
pub fn check_sql_tail(key: &str, sql: &Sql) {
    check_sql_as(key, sql, false, Part::Tail, false);
}

/// Like [`check_sql`], but only the first `sql.statements.len()` statements Rails recorded are
/// compared: for a window whose last statement the port cannot match (its `IN` list is bound in
/// the order the database returned the rows of a tie).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
pub fn check_sql_head(key: &str, sql: &Sql) {
    check_sql_as(key, sql, false, Part::Head, false);
}

/// Like [`check_sql`], for an assertion whose value is an unloaded relation
/// (`{"__relation": class, "unloaded_sql": ..}`) or a `to_sql` text: the one statement the port's query sends is
/// compared with the relation's SQL text (or, for a list of texts, each statement with its text).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
pub fn check_relation_sql(key: &str, sql: &Sql) {
    check_sql_as(key, sql, true, Part::All, false);
}

/// Which of Rails' recorded statements a check compares.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    All,
    /// The last `sql.statements.len()`.
    Tail,
    /// The first `sql.statements.len()`.
    Head,
}

fn check_sql_as(key: &str, sql: &Sql, unloaded: bool, part: Part, pinned: bool) {
    check_sql_rec(key, sql, unloaded, part, pinned, NodeSource::Compile);
}

/// The whole compiled SQL of the node an Arel assertion recorded (`observed: node_sql`), as the
/// `compiles` record `check_sql` reads.
fn node_record(st: &mut State, key: &str) -> Value {
    let a = lookup(st, key, false);
    // An `assert_kind_of` / `assert_instance_of` records the object under test as `subject`; an equality
    // records the node as its value (or expected).
    let node = if a["subject"]["__node"].is_string() {
        &a["subject"]
    } else if a["value"]["__node"].is_string() {
        &a["value"]
    } else {
        &a["expected"]
    };
    assert!(
        node["__node"].is_string(),
        "oracle: `{}`: {key} recorded no Arel node (kind {}), so it has no node SQL",
        st.id,
        a["kind"]
    );
    let mut d = node["sql"][st.dialect.arel_key()].clone();
    // A node built on `Attribute.new(nil, nil)` cannot compile in Rails; the recording binds it to `users`
    // and keeps that text as `bound_sql`.
    if d["sql"].is_null() && d["bound_sql"].is_string() {
        d = json!({ "sql": d["bound_sql"] });
    }
    json!({ "dialects": { st.dialect.arel_key(): d } })
}

/// The `idx`-th object the test built, as the `compiles` record `check_sql` reads.
#[allow(
    clippy::needless_pass_by_ref_mut,
    reason = "pub signature is frozen; the tests pass &mut"
)]
fn subject_record(st: &mut State, idx: usize) -> Value {
    let node = st.trace["subjects"][idx].clone();
    assert!(
        node["__node"].is_string(),
        "oracle: `{}`: the recording holds no subject {idx} (it has {})",
        st.id,
        st.trace["subjects"].as_array().map_or(0, Vec::len)
    );
    let mut d = node["sql"][st.dialect.arel_key()].clone();
    if d["sql"].is_null() && d["bound_sql"].is_string() {
        d = json!({ "sql": d["bound_sql"] });
    }
    json!({ "dialects": { st.dialect.arel_key(): d } })
}

#[allow(
    clippy::too_many_lines,
    reason = "one Rails test row ported as a single function; splitting it would diverge from the Rails test it mirrors"
)]
fn check_sql_rec(key: &str, sql: &Sql, unloaded: bool, part: Part, pinned: bool, node: NodeSource) {
    let mut guard = lock(&STATE);
    let st = guard
        .as_mut()
        .unwrap_or_else(|| panic!("oracle: no test in progress; create a `Cx` first"));
    let a = match node {
        NodeSource::Assertion => node_record(st, key),
        NodeSource::Subject(idx) => subject_record(st, idx),
        NodeSource::Compile => lookup(st, key, true),
        NodeSource::CompileOwn => {
            // The test names its own visitor (`Arel::Visitors::PostgreSQL`): the entry reads as if every
            // dialect had compiled that text.
            let mut rec = lookup(st, key, true);
            let own = rec["own"]["value"].clone();
            let mut dialects = serde_json::Map::new();
            for d in ["postgresql", "mysql", "sqlite"] {
                dialects.insert(d.to_owned(), json!({ "sql": own }));
            }
            rec["dialects"] = Value::Object(dialects);
            rec
        }
    };
    // Each Rails statement with the values it bound (Active Record only: Arel
    // traces inline their literals).
    let rails: Vec<(String, Option<Vec<Value>>)> = if st.arel {
        let d = &a["dialects"][st.dialect.arel_key()];
        let Some(s) = d["sql"].as_str() else {
            // Rails raised on this dialect. A port that was refused too sent nothing: that is the
            // same outcome, and it is a check (perturbed, the claim is reversed and must fail).
            if sql.statements.is_empty() && d["error"].is_string() {
                assert!(
                    !perturb_on(),
                    "oracle: `{}` at {key}: perturbed, Rails raised {} and loco-orm refused too",
                    st.id,
                    d["error"]
                );
                st.tally.checks += 1;
                return;
            }
            let msg = format!("Rails raised {} on this dialect", d["error"]);
            return skip(st, key, &msg);
        };
        // A value Rails took from the wall clock (the trace marks the compile volatile)
        // is not compared; perturbed, it is corrupted like any other and must fail.
        let volatile = a["volatile"] == Value::Bool(true)
            && a["volatile_paths"].as_array().is_some_and(|paths| {
                let want = format!("dialects.{}.sql", st.dialect.arel_key());
                paths.iter().any(|p| p.as_str() == Some(want.as_str()))
            });
        if volatile && !pinned && !perturb_on() {
            return skip(st, key, "Rails recorded a volatile value (the wall clock)");
        }
        if s.trim().is_empty() && !perturb_on() {
            // Arel's SQLite visitor renders a `Lock` node as nothing, and so does loco-orm
            // (SPEC §4.8): there is no text to compare, but the claim is checkable. The
            // statement must have run and carry no lock clause. Perturbed, the empty text is
            // corrupted like any other and must fail.
            const LOCKS: [&str; 6] = [
                "FOR UPDATE",
                "FOR SHARE",
                "FOR NO KEY UPDATE",
                "FOR KEY SHARE",
                "NOWAIT",
                "SKIP LOCKED",
            ];
            let sent: Vec<String> = sql
                .statements
                .iter()
                .map(|t| t.to_ascii_uppercase())
                .collect();
            let locked = sent.iter().any(|t| LOCKS.iter().any(|l| t.contains(l)));
            assert!(
                !sent.is_empty() && !locked,
                "oracle: SQL mismatch in `{}` at {key}: Rails renders the lock as nothing on this \
                 dialect, loco-orm sent {:?}",
                st.id,
                sql.statements
            );
            st.tally.checks += 1;
            return;
        }
        vec![(s.to_owned(), None)]
    } else if unloaded
        && a["value"]
            .as_array()
            .is_some_and(|l| l.iter().all(Value::is_string))
    {
        // `assert_equal expected_sql, loaded_sql`: the value is the list of SQL texts a
        // `capture_sql` block collected (stable, where the whole test window is not).
        a["value"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|t| t.as_str().map(|t| (t.to_owned(), None)))
            .collect()
    } else if unloaded {
        let Some(text) = a["value"]["unloaded_sql"]
            .as_str()
            .or_else(|| a["value"].as_str())
        else {
            panic!("oracle: `{}` {key}: the recorded value is neither an unloaded relation nor its SQL", st.id);
        };
        vec![(text.to_owned(), None)]
    } else {
        if a["statements_volatile"] == Value::Bool(true) {
            return skip(st, key, "statements volatile");
        }
        a["statements"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|s| s["name"].as_str() != Some("TRANSACTION"))
            .filter_map(|s| {
                let binds = s["binds"].as_array().cloned();
                s["sql"].as_str().map(|sql| (sql.to_owned(), binds))
            })
            .filter(|(s, _)| {
                !matches!(
                    s.split_whitespace()
                        .next()
                        .map(str::to_ascii_uppercase)
                        .as_deref(),
                    Some("BEGIN" | "COMMIT" | "ROLLBACK" | "SAVEPOINT" | "RELEASE")
                )
            })
            .collect()
    };
    let rails: Vec<(String, Option<Vec<Value>>)> = match part {
        Part::Tail => {
            let skip = rails.len().saturating_sub(sql.statements.len());
            rails.into_iter().skip(skip).collect()
        }
        Part::Head => rails.into_iter().take(sql.statements.len()).collect(),
        Part::All => rails,
    };
    let rails: Vec<(String, Option<Vec<Value>>)> = if perturb_on() {
        rails
            .into_iter()
            .map(|(s, b)| (format!("{s} PERTURBED"), b))
            .collect()
    } else {
        rails
    };
    let mut problems = String::new();
    if rails.is_empty() && sql.statements.is_empty() {
        problems.push_str("an empty capture on both sides compares nothing\n");
    }
    if rails.len() != sql.statements.len() {
        let _ = writeln!(
            problems,
            "Rails sent {} statement(s), loco-orm {}",
            rails.len(),
            sql.statements.len()
        );
    }
    let mut modes = Vec::new();
    if problems.is_empty() {
        for (i, ((r, rb), l)) in rails.iter().zip(&sql.statements).enumerate() {
            match mode(st, key, r, l, sql.binds_of(i)).and_then(|m| {
                same_binds(rb.as_deref(), sql.binds_of(i))?;
                Ok(m)
            }) {
                Ok(m) => {
                    if let Mode::Equivalent(reason) = &m {
                        dump_equivalent(st, key, reason, r, rb.as_deref(), l, sql.binds_of(i));
                    }
                    modes.push(m);
                }
                Err(msg) => problems.push_str(&msg),
            }
        }
    }
    if problems.is_empty() {
        for m in modes {
            match m {
                Mode::Identical => st.tally.identical += 1,
                Mode::Fragment => st.tally.fragment += 1,
                Mode::Equivalent(reason) => {
                    st.tally.equivalent += 1;
                    eprintln!("oracle: {} {key}: SQL equivalent ({reason})", st.id);
                }
            }
        }
        st.tally.checks += 1;
        return;
    }
    let id = st.id.clone();
    let dialect = st.dialect.trace_dir();
    drop(guard);
    let (r, l) = shown(&rails, sql);
    panic!(
        "oracle: SQL mismatch in `{id}` at {key} ({dialect})\n{problems}\
         --- Rails (normalised)\n{}\n+++ loco-orm (normalised)\n{}\n\
         If the two are equivalent for a reason on the closed list (redundant-parentheses, \
         explicit-as, explicit-asc, bind-vs-literal, star-vs-columns, not-equal-spelling, \
         result-type-cast, unqualified-column, exists-select-list, count-derived-table, outer-join-spelling, join-alias-name, on-term-order), add an entry to manifest/sql-equivalences.d/<unit>.toml (never to sql-equivalences.toml).",
        r.join("\n"),
        l.join("\n")
    );
}

/// Both sides normalised, one statement per line, with their binds.
fn shown(rails: &[(String, Option<Vec<Value>>)], sql: &Sql) -> (Vec<String>, Vec<String>) {
    let r = rails
        .iter()
        .map(|(s, b)| {
            let text = sql::render(&sql::tokens(s));
            match b {
                Some(b) => format!("{text}  binds {}", Value::from(b.clone())),
                None => text,
            }
        })
        .collect();
    let l = sql
        .statements
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let text = sql::render(&sql::tokens(s));
            match sql.binds_of(i) {
                [] => text,
                b => format!("{text}  binds {b:?}"),
            }
        })
        .collect();
    (r, l)
}

/// `ORACLE_EQUIV_DUMP=<file>`: one JSON line per accepted equivalence, with both texts and both
/// lists of binds, for `tools/equiv_replay.py` to run them on real rows.
fn dump_equivalent(
    st: &State,
    key: &str,
    reason: &str,
    rails: &str,
    rails_binds: Option<&[Value]>,
    loco: &str,
    loco_binds: &[loco_orm::Value],
) {
    let Ok(path) = std::env::var("ORACLE_EQUIV_DUMP") else {
        return;
    };
    let line = json!({
        "test": st.id,
        "key": key,
        "dialect": st.dialect.trace_dir(),
        "arel": st.arel,
        "fragment": st.arel && sql::is_fragment(&sql::tokens(rails)),
        "reason": reason,
        "rails": rails,
        "rails_binds": rails_binds,
        "loco": loco,
        "loco_binds": loco_binds.iter().map(tagged_bind).collect::<Vec<_>>(),
        "rails_tokens": sql::render(&sql::tokens(rails)),
        "loco_tokens": sql::render(&sql::tokens(loco)),
    });
    let written = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .and_then(|mut f| f.write_all(format!("{line}\n").as_bytes()));
    assert!(
        written.is_ok(),
        "oracle: cannot write ORACLE_EQUIV_DUMP {path}: {written:?}"
    );
}

/// A bind as `[variant, text]`, so a reader outside Rust can bind the same value again.
fn tagged_bind(v: &loco_orm::Value) -> Value {
    use loco_orm::Value as V;
    match v {
        V::Null => json!(["null", null]),
        V::Bool(b) => json!(["bool", b]),
        V::I16(n) => json!(["i16", n]),
        V::I32(n) => json!(["i32", n]),
        V::I64(n) => json!(["i64", n]),
        V::F32(n) => json!(["f32", n]),
        V::F64(n) => json!(["f64", n]),
        V::Text(s) => json!(["text", s]),
        V::Bytes(b) => json!(["bytes", b]),
        V::Timestamp(t) => json!(["timestamp", t.to_rfc3339()]),
        V::NaiveDateTime(t) => json!(["datetime", t.to_string()]),
        V::Date(d) => json!(["date", d.to_string()]),
        V::Time(t) => json!(["time", t.to_string()]),
        V::Uuid(u) => json!(["uuid", u.to_string()]),
        V::Decimal(d) => json!(["decimal", d.to_string()]),
        V::Numeric(d) => json!(["decimal", d]),
        V::Json(j) => json!(["json", j]),
        V::Array(a) => json!(["array", a.iter().map(tagged_bind).collect::<Vec<_>>()]),
        // `Value` is `#[non_exhaustive]`: a new variant must be added here before it is replayed.
        #[allow(unreachable_patterns, reason = "non_exhaustive outside loco-orm")]
        other => json!(["unknown", format!("{other:?}")]),
    }
}

enum Mode {
    Identical,
    Fragment,
    Equivalent(String),
}

/// Where Rails bound values too (Active Record statements), loco-orm must bind the
/// same ones, in order: two statements with the same placeholders are only the same
/// query when the values agree.
fn same_binds(rails: Option<&[Value]>, loco: &[loco_orm::Value]) -> Result<(), String> {
    let Some(rails) = rails else {
        return Ok(());
    };
    if rails.len() != loco.len() {
        // A literal on one side and a bind on the other: the text comparison and
        // its `bind-vs-literal` entry decide.
        return Ok(());
    }
    rails
        .iter()
        .zip(loco)
        .position(|(r, l)| !sql::json_bind_matches(r, l))
        .map_or(Ok(()), |i| {
            Err(format!(
                "bind {} differs: Rails bound {}, loco-orm {:?}\n",
                i + 1,
                rails[i],
                loco[i]
            ))
        })
}

fn mode(
    st: &State,
    key: &str,
    rails: &str,
    loco: &str,
    binds: &[loco_orm::Value],
) -> Result<Mode, String> {
    let r = sql::tokens(rails);
    let l = sql::tokens(loco);
    if r == l {
        return Ok(Mode::Identical);
    }
    if st.arel && sql::is_fragment(&r) && sql::contains(&l, &r) {
        return Ok(Mode::Fragment);
    }
    let d = st.dialect.trace_dir();
    for e in equivalences() {
        if e.test == st.id
            && e.key == key
            && (e.dialect == d || e.dialect == "all")
            && e.rails == r
            && e.loco == l
        {
            return match sql::reason_holds(
                &e.reason,
                &r,
                &l,
                binds,
                st.arel && sql::is_fragment(&r),
                if st.arel {
                    sql::Schema::arel()
                } else {
                    sql::Schema::active_record()
                },
            ) {
                Some(true) => Ok(Mode::Equivalent(e.reason.clone())),
                Some(false) => Err(format!(
                    "sql-equivalences entry (sql-equivalences.toml or .d/*.toml) for {key} claims `{}`, which does not hold\n",
                    e.reason
                )),
                None => Err(format!(
                    "sql-equivalences: unknown reason `{}`\n",
                    e.reason
                )),
            };
        }
    }
    Err("not identical, and no sql-equivalences entry matches (add new ones to sql-equivalences.d/<unit>.toml)\n".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instants_relate() {
        let at = |s: &str| chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S").unwrap();
        let (a, b) = (at("2026-01-01 00:00:00"), at("2026-01-01 00:00:01"));
        assert!(Instants::Equal.holds(a, a) && !Instants::Equal.holds(a, b));
        assert!(Instants::Before.holds(a, b) && !Instants::Before.holds(b, a));
        assert!(Instants::NotEqual.holds(a, b) && !Instants::NotEqual.holds(a, a));
        assert!(Instants::Changed.holds(b, a) && !Instants::Changed.holds(b, b));
        assert_eq!(Instants::NotEqual.rails_kind(), "refute_equal");
        assert_eq!(Instants::Changed.rails_kind(), "assert_changes");
    }

    fn running(id: &str, trace: Value) -> State {
        State {
            id: id.to_owned(),
            dialect: Dialect::Sqlite,
            arel: false,
            trace,
            file: PathBuf::new(),
            seen: HashMap::new(),
            tally: Tally::default(),
        }
    }

    #[test]
    fn an_assertion_left_out_is_listed_and_is_no_check() {
        let trace = json!({ "assertions": [{ "line": 3, "occurrence": 0, "kind": "assert_predicate", "value": true }] });
        let mut st = running("a", trace);
        leave_out(&mut st, "L3", &["assert_predicate"], "why");
        assert_eq!(st.tally.checks, 0);
        assert_eq!(
            st.tally.unchecked,
            [json!({ "key": "L3", "kind": "assert_predicate", "why": "why" })]
        );
    }

    #[test]
    #[should_panic(expected = "is a \"assert_equal\" in Rails")]
    fn an_assertion_of_another_kind_is_not_left_out() {
        let trace = json!({ "assertions": [{ "line": 3, "occurrence": 0, "kind": "assert_equal", "value": 1 }] });
        leave_out(&mut running("a", trace), "L3", &["assert_predicate"], "why");
    }

    #[test]
    fn a_skip_marks_only_its_own_test() {
        let gapped = |st: &Option<State>| st.as_ref().is_some_and(|st| st.tally.gapped);
        let mut state = Some(running("a", json!({})));
        mark_reported(&mut state, "b");
        assert!(!gapped(&state), "b stopped while a was running");
        mark_reported(&mut state, "a");
        assert!(gapped(&state));
        mark_reported(&mut None, "a");
    }

    #[test]
    fn a_yes_or_no_check_says_what_it_leaves_out() {
        let of = |rec: Value| answer_of(&rec);
        assert_eq!(of(json!({ "kind": "assert", "value": true })), "yes-no");
        assert_eq!(
            of(json!({ "kind": "assert_equal", "value": 3 })),
            "recorded"
        );
        let object = json!({ "__object": "Version", "ivars": {} });
        assert_eq!(
            of(json!({ "kind": "assert_equal", "value": object })),
            "unrecorded"
        );
        let random = json!({
            "kind": "assert_equal", "value": "x", "volatile": true, "volatile_paths": ["value"],
        });
        assert_eq!(of(random), "unrecorded");
    }

    #[test]
    fn a_report_line_is_one_write() {
        struct Writes(Vec<Vec<u8>>);
        impl std::io::Write for Writes {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                self.0.push(buf.to_vec());
                Ok(buf.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let mut out = Writes(Vec::new());
        write_line(&mut out, &json!({ "id": "a", "sql": { "identical": 1 } })).unwrap();
        assert_eq!(
            out.0,
            [b"{\"id\":\"a\",\"sql\":{\"identical\":1}}\n".to_vec()]
        );
    }

    #[test]
    fn labels() {
        assert_eq!(variant_label("Error::NotFound"), "not_found");
        assert_eq!(
            variant_label("ForeignKeyViolation"),
            "foreign_key_violation"
        );
    }

    #[test]
    fn masks_and_compares() {
        let mut e = json!([{"__record": "A", "attributes": {"id": 1, "t": "x"}}]);
        mask(&mut e, "[0].attributes.t");
        let a = json!([{"__record": "B", "attributes": {"id": 1, "t": "y"}}]);
        assert!(compare(&e, &a, "").is_ok());
        assert!(compare(&perturb(&e), &a, "").is_err());
        assert!(compare(
            &json!({"__decimal": "105.0"}),
            &json!({"__decimal": "105"}),
            ""
        )
        .is_ok());
        assert!(compare(&json!(5), &json!(5.0), "").is_ok());
    }

    #[test]
    fn active_model_rows_have_one_trace_for_both_dialects() {
        // Every manifest row of the area resolves to a recorded test, on either dialect.
        let ids: Vec<&Row> = manifest()
            .values()
            .filter(|r| r.area == "activemodel")
            .collect();
        assert!(!ids.is_empty());
        for r in ids {
            assert!(r.id.starts_with("am__"), "{}", r.id);
            for d in [Dialect::Sqlite, Dialect::Postgres] {
                assert!(trace_exists(&r.id, d) && recorded_on(&r.id, d).is_some());
                let (arel, trace, file) = served(&r.id, d);
                assert!(!arel && trace["assertions"].is_array(), "{}", r.id);
                assert!(file.starts_with(root().join("oracle/traces/am")));
            }
        }
    }

    #[test]
    fn failures_read_errors_or_the_last_validation() {
        let entry = |t: Value| json!([{ "attribute": "title", "type": t, "message": "m", "full_message": "Title m" }]);
        let run = |t: Value| json!({ "model": "Topic", "valid": false, "errors": entry(t) });
        let a = json!({ "validations": [run(json!({"__sym": "blank"})), run(json!({"__sym": "too_short"}))] });
        let want = |t: &str| json!([failure("title", t, "m")]);
        assert_eq!(recorded_failures(&a), Some(want("too_short")));
        let a =
            json!({ "errors": entry(json!("m")), "validations": [run(json!({"__sym": "blank"}))] });
        assert_eq!(recorded_failures(&a), Some(want("custom")));
        assert_eq!(recorded_failures(&json!({ "value": 1 })), None);
        let mut masked = a;
        masked["volatile_paths"] = json!(["errors[0].message"]);
        let got = recorded_failures(&masked).unwrap();
        assert!(compare(&got, &json!([failure("title", "custom", "other")]), "").is_ok());
        assert!(compare(&got, &json!([failure("name", "custom", "m")]), "").is_err());
    }

    #[test]
    fn two_files_map_a_class_to_one_error() {
        let doc =
            |v: &str| -> toml::Table { format!("[exceptions]\nX = \"{v}\"").parse().unwrap() };
        let mut out = HashMap::new();
        merge_exceptions(&doc("Error::NotFound"), Path::new("a.toml"), &mut out);
        merge_exceptions(&doc("Error::NotFound"), Path::new("b.toml"), &mut out);
        assert_eq!(out["X"], ["not_found"]);
        let other = std::panic::catch_unwind(move || {
            merge_exceptions(&doc("Error::Stale"), Path::new("c.toml"), &mut out);
        });
        assert!(other.is_err());
    }

    fn block() -> Value {
        json!({
            "line": 10, "occurrence": 0, "kind": "assert_queries_count", "passed": true,
            "volatile": true,
            "volatile_paths": ["inner[1].value.attributes.updated_at", "inner[2].value"],
            "inner": [
                {"kind": "assert", "value": true},
                {"kind": "assert_equal", "value": {"__record": "A", "attributes": {"id": 1, "updated_at": "t"}}},
                {"kind": "assert_equal", "value": 7},
                {"kind": "assert_equal", "value": {"__opaque": "Thing"}},
            ],
        })
    }

    fn state(list: &Value) -> State {
        State {
            id: "t".into(),
            dialect: Dialect::Sqlite,
            arel: false,
            trace: json!({ "assertions": list }),
            file: PathBuf::new(),
            seen: HashMap::new(),
            tally: Tally::default(),
        }
    }

    #[test]
    fn nested_keys_parse() {
        let k = parse_key("L7#2/3:assert_equal");
        assert_eq!(
            (k.line, k.occ, k.inner),
            (7, Some(2), Some((3, "assert_equal".into())))
        );
        let k = parse_key("L7/0:refute");
        assert_eq!(
            (k.line, k.occ, k.inner),
            (7, None, Some((0, "refute".into())))
        );
        let k = parse_key("L7");
        assert_eq!((k.line, k.occ, k.inner), (7, None, None));
    }

    #[test]
    fn nested_lookup_addresses_each_inner_and_keeps_outer_keys() {
        let mut other = block();
        other["occurrence"] = json!(1);
        other["inner"] = json!([{"kind": "assert", "value": false}]);
        other["volatile"] = Value::Null;
        let mut st = state(&json!([block(), other]));
        assert_eq!(
            lookup(&mut st, "L10", false)["kind"],
            "assert_queries_count"
        );
        assert_eq!(lookup(&mut st, "L10/0:assert", false)["value"], json!(true));
        assert_eq!(
            lookup(&mut st, "L10/2:assert_equal", false)["value"],
            json!(7)
        );
        // a repeat of the outer block is picked with `#n`, and the outer counter
        // is not advanced by nested lookups
        assert_eq!(
            lookup(&mut st, "L10#1/0:assert", false)["value"],
            json!(false)
        );
        assert_eq!(lookup(&mut st, "L10", false)["occurrence"], json!(1));
    }

    #[test]
    #[should_panic(expected = "none at index 9")]
    fn nested_lookup_out_of_range_panics() {
        let mut st = state(&json!([block()]));
        lookup(&mut st, "L10/9:assert", false);
    }

    #[test]
    fn nested_values_mask_skip_and_perturb() {
        let outer = block();
        // volatile path inside inner 1 is masked, the rest compares
        let rec = nested("t", "L10/1:assert_equal", &outer, 1, "assert_equal");
        let Expected::Value(mut e) = expected_of(&rec) else {
            panic!("skip")
        };
        let got = json!({"__record": "B", "attributes": {"id": 1, "updated_at": "other"}});
        assert_eq!(compare(&e, &got, ""), Ok(()));
        e = perturb(&e);
        assert!(compare(&e, &got, "").is_err());
        let wrong_id = json!({"__record": "B", "attributes": {"id": 2, "updated_at": "other"}});
        let Expected::Value(e) = expected_of(&rec) else {
            panic!("skip")
        };
        assert!(compare(&e, &wrong_id, "").is_err());
        // a volatile root is a skip, an opaque inner is a skip, a stable inner compares
        assert!(matches!(
            expected_of(&nested(
                "t",
                "L10/2:assert_equal",
                &outer,
                2,
                "assert_equal"
            )),
            Expected::Skip(_)
        ));
        assert!(matches!(
            expected_of(&nested(
                "t",
                "L10/3:assert_equal",
                &outer,
                3,
                "assert_equal"
            )),
            Expected::Skip(_)
        ));
        let Expected::Value(v) = expected_of(&nested("t", "L10/0:assert", &outer, 0, "assert"))
        else {
            panic!("skip")
        };
        assert_eq!(v, json!(true));
        assert_eq!(perturb(&v), json!(false));
    }

    #[test]
    fn nested_of_failed_outer_is_skip() {
        let mut outer = block();
        outer["passed"] = json!(false);
        assert!(matches!(
            expected_of(&nested("t", "L10/0:assert", &outer, 0, "assert")),
            Expected::Skip(_)
        ));
    }

    #[test]
    #[should_panic(expected = "an empty capture on both sides compares nothing")]
    fn check_sql_rejects_an_empty_capture() {
        // Rails recorded no statement for the line and loco-orm sent none: nothing was compared.
        let mut st = state(
            &json!([{"line": 5, "occurrence": 0, "kind": "assert_queries", "statements": []}]),
        );
        st.file = PathBuf::from("t.toml");
        *lock(&STATE) = Some(st);
        let empty = Sql {
            statements: Vec::new(),
            binds: Vec::new(),
        };
        let outcome = std::panic::catch_unwind(|| check_sql("L5", &empty));
        *lock(&STATE) = None;
        if let Err(e) = outcome {
            std::panic::resume_unwind(e);
        }
    }

    #[test]
    #[should_panic(expected = "nothing recorded for key L99")]
    fn nested_key_with_missing_outer_panics() {
        let mut st = state(&json!([block()]));
        lookup(&mut st, "L99/0:assert", false);
    }

    #[test]
    #[should_panic(expected = "was recorded as \"assert_equal\", not assert")]
    fn nested_kind_mismatch_panics() {
        let mut st = state(&json!([block()]));
        lookup(&mut st, "L10/1:assert", false);
    }

    #[test]
    #[should_panic(expected = "must look like")]
    fn nested_key_without_kind_is_rejected() {
        parse_key("L10/1");
    }

    #[test]
    fn nested_assert_not_names_refute_and_whole_inner_volatile_skips() {
        let mut outer = block();
        outer["inner"] =
            json!([{"kind": "refute", "value": false}, {"kind": "assert", "value": true}]);
        outer["volatile_paths"] = json!(["inner[1]"]);
        let rec = nested("t", "L10/0:assert_not", &outer, 0, "assert_not");
        assert_eq!(rec["kind"], "refute");
        // a volatile path that is exactly `inner[1]` skips that inner entirely
        let rec = nested("t", "L10/1:assert", &outer, 1, "assert");
        assert!(matches!(expected_of(&rec), Expected::Skip(_)));
    }
}
