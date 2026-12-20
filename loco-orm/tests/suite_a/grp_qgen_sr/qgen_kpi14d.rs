//! KPI 14, fourth generator (D1404): random migration sequences applied to identical SQLite
//! and PostgreSQL databases (the latter when `ORM_PG_URL` is set), with data seeded between
//! steps. Steps: create / drop / rename table; add / remove / rename column; change a
//! column's type, default and nullability; add / remove an index (unique, partial,
//! multi-column), foreign key and check. After every step the reflected schema (normalised
//! across the two dialects) must agree and the data must match an oracle kept in Rust; then
//! the step is rolled back (`down(1)`), which must give back the previous schema and data,
//! and applied again, which must give back the new ones.
//! `QGEN_STEPS` (default 60) and `QGEN_SEED` set the round; `QGEN_LOG` prints each step.
//! Run with `--test-threads=1`.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap
)]

use super::common;

use std::collections::BTreeMap;

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{ColumnBuilder, TableBuilder};
use loco_orm::migrate::{Migrations, Migrator};
use loco_orm::raw;
use loco_orm::Db;
use loco_orm::Reflect as _;

struct Rng(u64);
impl Rng {
    const fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    const fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    const fn chance(&mut self, one_in: u64) -> bool {
        self.below(one_in) == 0
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Col {
    name: String,
    int: bool,
    null: bool,
    def: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
struct Ix {
    cols: Vec<String>,
    unique: bool,
    partial: bool,
}

#[derive(Clone, Debug, PartialEq)]
struct Fk {
    col: String,
    parent: String,
    cascade: bool,
}

type Row = BTreeMap<String, Option<String>>;

#[derive(Clone, Default)]
struct Tbl {
    cols: Vec<Col>,
    rows: Vec<(i64, Row)>,
    next_id: i64,
    idx: Vec<Ix>,
    fks: Vec<Fk>,
    checks: Vec<(String, String, String)>, // name, column, sql
}

#[derive(Clone, Default)]
struct Model {
    tables: BTreeMap<String, Tbl>,
    serial: u64,
}

impl Model {
    fn name(&mut self, p: &str) -> String {
        self.serial += 1;
        format!("{p}{}", self.serial)
    }
}

#[derive(Clone, Debug)]
enum Step {
    Create(String, Vec<Col>),
    Drop(String, Vec<Col>),
    RenameTable(String, String),
    AddCol(String, Col),
    RemoveCol(String, Col),
    RenameCol(String, String, String),
    IntToStr(String, Col),
    Default(String, Col, Option<String>),
    Null(String, String, bool),
    AddIdx(String, Ix),
    RemoveIdx(String, Ix),
    AddFk(String, Fk),
    RemoveFk(String, Fk),
    AddCheck(String, String, String, String),
    RemoveCheck(String, String, String),
}

fn dv(int: bool, v: Option<&str>) -> DefaultValue {
    match v {
        None => DefaultValue::none(),
        Some(s) if int => DefaultValue::from(s.parse::<i64>().unwrap()),
        Some(s) => DefaultValue::from(s),
    }
}

fn cdef(c: &mut ColumnBuilder, col: &Col) {
    if col.int {
        c.integer();
    } else {
        c.string();
    }
    if col.null {
        c.null();
    }
    if let Some(d) = &col.def {
        c.default(dv(col.int, Some(d)));
    }
}

fn tcol(t: &mut TableBuilder, col: &Col) {
    let c = if col.int {
        t.integer(&col.name)
    } else {
        t.string(&col.name)
    };
    if col.null {
        c.null();
    }
    if let Some(d) = &col.def {
        c.default(dv(col.int, Some(d)));
    }
}

fn index(s: &mut Schema, t: &str, ix: &Ix, add: bool) {
    let cols: Vec<String> = ix.cols.clone();
    let b = if add {
        s.add_index(t, cols)
    } else {
        s.remove_index(t, cols)
    };
    if ix.unique {
        b.unique();
    }
    if ix.partial {
        b.where_(format!("{} IS NOT NULL", ix.cols[0]));
    }
}

fn fk(s: &mut Schema, t: &str, f: &Fk, add: bool) {
    let b = if add {
        s.add_foreign_key(t, &f.parent).column(f.col.as_str())
    } else {
        s.remove_foreign_key(t, &f.parent).column(f.col.as_str())
    };
    if f.cascade {
        b.on_delete(OnDelete::Cascade);
    }
}

impl Change for Step {
    fn change(&self, s: &mut Schema) {
        match self {
            Self::Create(t, cols) => s.create_table(t, |b| {
                b.id();
                for c in cols {
                    tcol(b, c);
                }
            }),
            Self::Drop(t, cols) => s.drop_table_with(t, |b| {
                b.id();
                for c in cols {
                    tcol(b, c);
                }
            }),
            Self::RenameTable(a, b) => s.rename_table(a, b),
            Self::AddCol(t, c) => s.add_column(t, &c.name, |b| cdef(b, c)),
            Self::RemoveCol(t, c) => s.remove_column_with(t, &c.name, |b| cdef(b, c)),
            Self::RenameCol(t, a, b) => s.rename_column(t, a, b),
            Self::IntToStr(t, c) => {
                let mut to = c.clone();
                to.int = false;
                // Back to an integer needs a cast: Rails' `change_column` adds no `USING`.
                s.change_column(t, &c.name, |b| cdef(b, &to))
                    .from(|b| cdef(b, c))
                    .using_back(&format!("\"{}\"::integer", c.name));
            }
            Self::Default(t, c, to) => s.change_column_default(
                t,
                &c.name,
                dv(c.int, c.def.as_deref()),
                dv(c.int, to.as_deref()),
            ),
            Self::Null(t, c, nullable) => {
                s.change_column_null(t, c, *nullable);
            }
            Self::AddIdx(t, ix) => index(s, t, ix, true),
            Self::RemoveIdx(t, ix) => index(s, t, ix, false),
            Self::AddFk(t, f) => fk(s, t, f, true),
            Self::RemoveFk(t, f) => fk(s, t, f, false),
            Self::AddCheck(t, n, _, sql) => s.add_check_constraint(t, n, sql),
            Self::RemoveCheck(t, n, sql) => s.remove_check_constraint(t, n, sql),
        }
    }
}

/// What the step loses for good (table, column): a rollback restores the schema, not that data.
fn lost(step: &Step) -> Option<(String, Option<String>)> {
    match step {
        Step::Drop(t, _) => Some((t.clone(), None)),
        Step::RemoveCol(t, c) => Some((t.clone(), Some(c.name.clone()))),
        _ => None,
    }
}

fn apply(m: &mut Model, step: &Step) {
    match step {
        Step::Create(t, cols) => {
            m.tables.insert(
                t.clone(),
                Tbl {
                    cols: cols.clone(),
                    next_id: 1,
                    ..Tbl::default()
                },
            );
        }
        Step::Drop(t, _) => {
            m.tables.remove(t);
        }
        Step::RenameTable(a, b) => {
            let tbl = m.tables.remove(a).unwrap();
            m.tables.insert(b.clone(), tbl);
            for t in m.tables.values_mut() {
                for f in &mut t.fks {
                    if &f.parent == a {
                        f.parent.clone_from(b);
                    }
                }
            }
        }
        Step::AddCol(t, c) => {
            let tbl = m.tables.get_mut(t).unwrap();
            tbl.cols.push(c.clone());
            for (_, r) in &mut tbl.rows {
                r.insert(c.name.clone(), c.def.clone());
            }
        }
        Step::RemoveCol(t, c) => {
            let tbl = m.tables.get_mut(t).unwrap();
            tbl.cols.retain(|x| x.name != c.name);
            for (_, r) in &mut tbl.rows {
                r.remove(&c.name);
            }
        }
        Step::RenameCol(t, a, b) => {
            let tbl = m.tables.get_mut(t).unwrap();
            for c in &mut tbl.cols {
                if &c.name == a {
                    c.name.clone_from(b);
                }
            }
            for (_, r) in &mut tbl.rows {
                let v = r.remove(a).unwrap();
                r.insert(b.clone(), v);
            }
            for ix in &mut tbl.idx {
                for c in &mut ix.cols {
                    if c == a {
                        c.clone_from(b);
                    }
                }
            }
            for f in &mut tbl.fks {
                if &f.col == a {
                    f.col.clone_from(b);
                }
            }
            for k in &mut tbl.checks {
                if &k.1 == a {
                    k.1.clone_from(b);
                    k.2 = k.2.replace(a.as_str(), b);
                }
            }
        }
        Step::IntToStr(t, c) => {
            let tbl = m.tables.get_mut(t).unwrap();
            for x in &mut tbl.cols {
                if x.name == c.name {
                    x.int = false;
                }
            }
        }
        Step::Default(t, c, to) => {
            let tbl = m.tables.get_mut(t).unwrap();
            for x in &mut tbl.cols {
                if x.name == c.name {
                    x.def.clone_from(to);
                }
            }
        }
        Step::Null(t, c, n) => {
            let tbl = m.tables.get_mut(t).unwrap();
            for x in &mut tbl.cols {
                if &x.name == c {
                    x.null = *n;
                }
            }
        }
        Step::AddIdx(t, ix) => m.tables.get_mut(t).unwrap().idx.push(ix.clone()),
        Step::RemoveIdx(t, ix) => m.tables.get_mut(t).unwrap().idx.retain(|x| x != ix),
        Step::AddFk(t, f) => m.tables.get_mut(t).unwrap().fks.push(f.clone()),
        Step::RemoveFk(t, f) => m.tables.get_mut(t).unwrap().fks.retain(|x| x != f),
        Step::AddCheck(t, n, c, sql) => {
            m.tables
                .get_mut(t)
                .unwrap()
                .checks
                .push((n.clone(), c.clone(), sql.clone()));
        }
        Step::RemoveCheck(t, n, _) => m.tables.get_mut(t).unwrap().checks.retain(|k| &k.0 != n),
    }
}

fn is_parent(m: &Model, t: &str) -> bool {
    m.tables
        .values()
        .any(|x| x.fks.iter().any(|f| f.parent == t))
}

fn col_used(t: &Tbl, c: &str) -> bool {
    t.idx.iter().any(|i| i.cols.iter().any(|x| x == c))
        || t.fks.iter().any(|f| f.col == c)
        || t.checks.iter().any(|k| k.1 == c)
}

fn new_col(rng: &mut Rng, m: &mut Model, rows: bool) -> Col {
    let int = rng.chance(2);
    let null = rng.chance(2);
    let mut def = if rng.chance(2) {
        Some(if int {
            rng.below(5).to_string()
        } else {
            format!("d{}", rng.below(4))
        })
    } else {
        None
    };
    if !null && def.is_none() && rows {
        def = Some(if int { "1".into() } else { "d0".into() });
    }
    Col {
        name: m.name("c"),
        int,
        null,
        def,
    }
}

const fn pick<'a, T>(rng: &mut Rng, v: &'a [T]) -> Option<&'a T> {
    if v.is_empty() {
        None
    } else {
        Some(&v[rng.below(v.len() as u64) as usize])
    }
}

fn names(m: &Model) -> Vec<String> {
    m.tables.keys().cloned().collect()
}

fn unique_ok(t: &Tbl, cols: &[String], partial: bool) -> bool {
    let mut seen = std::collections::BTreeSet::new();
    for (_, r) in &t.rows {
        let vals: Vec<&Option<String>> = cols.iter().map(|c| &r[c]).collect();
        if vals.iter().any(|v| v.is_none()) || (partial && r[&cols[0]].is_none()) {
            continue;
        }
        if !seen.insert(vals) {
            return false;
        }
    }
    true
}

fn gen_step(rng: &mut Rng, m: &mut Model) -> Option<Step> {
    let ts = names(m);
    let mut kind = rng.below(100);
    if kind < 8 && ts.len() >= 6 {
        // Enough tables: spend the step on drops and renames instead.
        kind += 8;
    }
    if ts.is_empty() || kind < 8 {
        let t = m.name("gt");
        let n = 1 + rng.below(3);
        let cols = (0..n).map(|_| new_col(rng, m, false)).collect();
        return Some(Step::Create(t, cols));
    }
    let t = pick(rng, &ts)?.clone();
    let tbl = m.tables[&t].clone();
    let col = pick(rng, &tbl.cols).cloned();
    match kind {
        8..=11 => {
            if tbl.idx.is_empty()
                && tbl.fks.is_empty()
                && tbl.checks.is_empty()
                && !is_parent(m, &t)
            {
                Some(Step::Drop(t, tbl.cols))
            } else {
                None
            }
        }
        12..=15 => {
            let to = m.name("gt");
            Some(Step::RenameTable(t, to))
        }
        16..=25 => {
            let c = new_col(rng, m, !tbl.rows.is_empty());
            Some(Step::AddCol(t, c))
        }
        26..=31 => {
            let c = col?;
            // Rolling back re-adds the column: a NOT NULL one without a default cannot
            // be added to rows (Rails fails the same way), so it is only removed from
            // an empty table.
            let restorable = c.null || c.def.is_some() || tbl.rows.is_empty();
            (restorable && !col_used(&tbl, &c.name)).then_some(Step::RemoveCol(t, c))
        }
        32..=38 => {
            let c = col?;
            let to = m.name("r");
            Some(Step::RenameCol(t, c.name, to))
        }
        39..=44 => {
            let c = col?;
            let blocked =
                tbl.fks.iter().any(|f| f.col == c.name) || tbl.checks.iter().any(|k| k.1 == c.name);
            (c.int && !blocked).then_some(Step::IntToStr(t, c))
        }
        45..=52 => {
            let c = col?;
            let to = if rng.chance(3) {
                None
            } else if c.int {
                Some(rng.below(5).to_string())
            } else {
                Some(format!("d{}", rng.below(4)))
            };
            (to != c.def).then_some(Step::Default(t, c, to))
        }
        53..=58 => {
            let c = col?;
            if tbl.fks.iter().any(|f| f.col == c.name) {
                return None;
            }
            if !c.null {
                return Some(Step::Null(t, c.name, true));
            }
            let has_null = tbl.rows.iter().any(|(_, r)| r[&c.name].is_none());
            (!has_null).then_some(Step::Null(t, c.name, false))
        }
        59..=70 => {
            let n = 1 + rng.below(2) as usize;
            let mut cols: Vec<String> = Vec::new();
            for _ in 0..n {
                let c = pick(rng, &tbl.cols)?.name.clone();
                if !cols.contains(&c) {
                    cols.push(c);
                }
            }
            if tbl.idx.iter().any(|i| i.cols == cols) {
                return None;
            }
            let partial = rng.chance(3);
            let unique = rng.chance(2);
            if unique && !unique_ok(&tbl, &cols, partial) {
                return None;
            }
            Some(Step::AddIdx(
                t,
                Ix {
                    cols,
                    unique,
                    partial,
                },
            ))
        }
        71..=74 => Some(Step::RemoveIdx(t, pick(rng, &tbl.idx)?.clone())),
        75..=80 => {
            let c = col?;
            let parent = pick(rng, &ts)?.clone();
            if !c.int || parent == t || tbl.fks.iter().any(|f| f.col == c.name) {
                return None;
            }
            let ids: Vec<String> = m.tables[&parent]
                .rows
                .iter()
                .map(|r| r.0.to_string())
                .collect();
            if tbl
                .rows
                .iter()
                .any(|(_, r)| r[&c.name].as_ref().is_some_and(|v| !ids.contains(v)))
            {
                return None;
            }
            let cascade = rng.chance(2);
            Some(Step::AddFk(
                t,
                Fk {
                    col: c.name,
                    parent,
                    cascade,
                },
            ))
        }
        81..=83 => Some(Step::RemoveFk(t, pick(rng, &tbl.fks)?.clone())),
        84..=92 => {
            let c = col?;
            if !c.int {
                return None;
            }
            let sql = if rng.chance(2) {
                format!("{} >= 0", c.name)
            } else {
                format!("{} < 100", c.name)
            };
            let ok = tbl.rows.iter().all(|(_, r)| {
                r[&c.name].as_ref().is_none_or(|v| {
                    v.parse::<i64>().unwrap() >= 0 && v.parse::<i64>().unwrap() < 100
                })
            });
            ok.then(|| {
                let n = m.name("gk");
                Step::AddCheck(t, n, c.name, sql)
            })
        }
        _ => {
            let k = pick(rng, &tbl.checks)?.clone();
            Some(Step::RemoveCheck(t, k.0, k.2))
        }
    }
}

// ---- seeding ----

fn lit(c: &Col, v: Option<&String>) -> String {
    match v {
        None => "NULL".into(),
        Some(s) if c.int => s.clone(),
        Some(s) => format!("'{s}'"),
    }
}

/// One insert: `(table, sql, row)`; the row is what the model keeps when the insert works.
fn gen_insert(rng: &mut Rng, m: &Model) -> Option<(String, String, i64, Row)> {
    let ts = names(m);
    let t = pick(rng, &ts)?.clone();
    let tbl = &m.tables[&t];
    let id = tbl.next_id;
    let mut names_ = vec!["id".to_owned()];
    let mut vals = vec![id.to_string()];
    let mut row = Row::new();
    for c in &tbl.cols {
        let fk = tbl.fks.iter().find(|f| f.col == c.name);
        let v: Option<String> = if let Some(f) = fk {
            let ids: Vec<i64> = m.tables[&f.parent].rows.iter().map(|r| r.0).collect();
            if rng.chance(12) {
                Some("9999".into())
            } else if ids.is_empty() || (c.null && rng.chance(4)) {
                None
            } else {
                Some(ids[rng.below(ids.len() as u64) as usize].to_string())
            }
        } else if c.null && rng.chance(4) {
            None
        } else if c.int {
            let r = rng.below(20);
            Some(match r {
                0 => "-1".into(),
                1 => "150".into(),
                _ => (r % 6).to_string(),
            })
        } else {
            Some(format!("s{}", rng.below(6)))
        };
        // Leave a column out sometimes so its default (or NULL) applies.
        if (c.def.is_some() || c.null) && fk.is_none() && rng.chance(4) {
            row.insert(c.name.clone(), c.def.clone());
            continue;
        }
        names_.push(c.name.clone());
        vals.push(lit(c, v.as_ref()));
        row.insert(c.name.clone(), v);
    }
    let sql = format!(
        "INSERT INTO {t} ({}) VALUES ({})",
        names_.join(", "),
        vals.join(", ")
    );
    Some((t, sql, id, row))
}

// ---- digests ----

fn data_sql(
    t: &str,
    tbl: &Tbl,
    skip: Option<&(String, Option<String>)>,
) -> Option<(String, Vec<String>)> {
    if skip.is_some_and(|s| s.0 == t && s.1.is_none()) {
        return None;
    }
    let mut cols: Vec<&Col> = tbl
        .cols
        .iter()
        .filter(|c| !skip.is_some_and(|s| s.0 == t && s.1.as_deref() == Some(c.name.as_str())))
        .collect();
    cols.sort_by(|a, b| a.name.cmp(&b.name));
    let mut parts = vec!["CAST(id AS TEXT)".to_owned()];
    for c in &cols {
        parts.push(format!("coalesce(CAST({} AS TEXT), '~')", c.name));
    }
    let sql = format!(
        "SELECT {} FROM {t} ORDER BY {t}.id",
        parts.join(" || '|' || ")
    );
    Some((sql, cols.iter().map(|c| c.name.clone()).collect()))
}

fn model_data(m: &Model, skip: Option<&(String, Option<String>)>) -> Vec<String> {
    let mut out = Vec::new();
    for (t, tbl) in &m.tables {
        let Some((_, cols)) = data_sql(t, tbl, skip) else {
            continue;
        };
        let mut rows = tbl.rows.clone();
        rows.sort_by_key(|r| r.0);
        for (id, r) in rows {
            let mut line = format!("{t}:{id}");
            for c in &cols {
                line.push('|');
                line.push_str(r[c].as_deref().unwrap_or("~"));
            }
            out.push(line);
        }
    }
    out
}

async fn db_data(db: &Db, m: &Model, skip: Option<&(String, Option<String>)>) -> Vec<String> {
    let mut out = Vec::new();
    for (t, tbl) in &m.tables {
        let Some((sql, _)) = data_sql(t, tbl, skip) else {
            continue;
        };
        let rows: Vec<(String,)> = match raw::query(&sql).all().on(db).await {
            Ok(r) => r,
            Err(e) => {
                out.push(format!("{t}: ERR {e}"));
                continue;
            }
        };
        for (l,) in rows {
            out.push(format!("{t}:{l}"));
        }
    }
    out
}

/// The reflected schema as comparable lines. Types are reduced to what both dialects keep:
/// checks are only those the generator added (`gk…`); nothing dialect-specific is printed.
async fn schema_lines(db: &Db) -> Vec<String> {
    let mut out = Vec::new();
    let mut tables = db.schema().all_tables().await.unwrap();
    tables.retain(|t| t.name != "schema_migrations");
    tables.sort_by(|a, b| a.name.cmp(&b.name));
    for t in tables {
        out.push(format!("T {}", t.name));
        let mut cols = t.columns.clone();
        cols.sort_by(|a, b| a.name.cmp(&b.name));
        for c in cols {
            // SQLite spells the rowid alias `integer`, PostgreSQL a `bigint` identity.
            let ty = if c.primary_key {
                "Key".to_owned()
            } else {
                format!("{:?}", c.ty)
            };
            out.push(format!(
                "C {}.{} {} null={} def={:?} pk={}",
                t.name,
                c.name,
                ty,
                c.null,
                c.default_text(),
                c.primary_key
            ));
        }
        let mut idx: Vec<String> = t
            .indexes
            .iter()
            .map(|i| {
                format!(
                    "I {} {} [{}] unique={} partial={}",
                    t.name,
                    i.name,
                    i.columns.join(","),
                    i.unique,
                    i.where_clause.is_some()
                )
            })
            .collect();
        idx.sort();
        out.extend(idx);
        let mut fks: Vec<String> = t
            .foreign_keys
            .iter()
            .map(|f| {
                format!(
                    "F {} [{}] -> {}[{}] on_delete={:?}",
                    t.name,
                    f.columns.join(","),
                    f.to_table,
                    f.primary_keys.join(","),
                    f.on_delete
                )
            })
            .collect();
        fks.sort();
        out.extend(fks);
        let mut cks: Vec<String> = t
            .checks
            .iter()
            .filter(|k| k.name.as_deref().is_some_and(|n| n.contains("_gk")))
            .map(|k| format!("K {} {}", t.name, k.name.clone().unwrap_or_default()))
            .collect();
        cks.sort();
        out.extend(cks);
    }
    out
}

fn mig(steps: &[Step]) -> Migrations {
    let mut m = Migrations::new();
    for (i, s) in steps.iter().enumerate() {
        m = m.add(i as i64 + 1, &format!("s{}", i + 1), s.clone());
    }
    m
}

#[allow(
    clippy::format_push_string,
    reason = "test-only string building; fmt::Write would add an import for no gain"
)]
fn diff(a: &[String], b: &[String]) -> String {
    let only_a: Vec<&String> = a.iter().filter(|l| !b.contains(l)).collect();
    let only_b: Vec<&String> = b.iter().filter(|l| !a.contains(l)).collect();
    let mut out = format!("\n    only left: {only_a:?}\n    only right: {only_b:?}");
    if only_a.is_empty() && only_b.is_empty() {
        out.push_str(&format!(
            "\n    (same lines, other order or count)\n    left: {a:?}\n    right: {b:?}"
        ));
    }
    out
}

fn steps_n() -> usize {
    std::env::var("QGEN_STEPS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(60)
}
fn base() -> u64 {
    let Ok(v) = std::env::var("QGEN_SEED") else {
        return 0x1234_5678_9ABC_DEF1;
    };
    v.strip_prefix("0x").map_or_else(
        || v.parse().expect("QGEN_SEED"),
        |h| u64::from_str_radix(h, 16).expect("QGEN_SEED"),
    )
}

struct Side {
    db: Db,
    label: &'static str,
}

#[tokio::test]
async fn random_migrations_agree() {
    let seed = base();
    let log = std::env::var("QGEN_LOG").is_ok();
    let mut sides = vec![Side {
        db: common::sqlite().await,
        label: "sqlite",
    }];
    if let Some(db) = common::pg(&format!("kpi14d_{}", seed % 1_000_000)).await {
        sides.push(Side { db, label: "pg" });
    }
    let mut rng = Rng(seed | 1);
    let mut model = Model::default();
    let mut applied: Vec<Step> = Vec::new();
    let mut fails: Vec<String> = Vec::new();
    macro_rules! fail {
        ($($a:tt)*) => {{ fails.push(format!($($a)*)); }};
    }

    'steps: for n in 0..steps_n() {
        // Seed some rows between steps (same on every dialect; the first dialect decides the model).
        for _ in 0..rng.below(4) {
            let Some((t, sql, id, row)) = gen_insert(&mut rng, &model) else {
                break;
            };
            let mut results = Vec::new();
            for s in &sides {
                results.push(raw::execute(&sql).run().on(&s.db).await.is_ok());
            }
            if results.iter().any(|r| *r != results[0]) {
                fail!("step {n} seed `{sql}`: ok/err differs {results:?}");
                break 'steps;
            }
            if results[0] {
                let tbl = model.tables.get_mut(&t).unwrap();
                tbl.rows.push((id, row));
                tbl.next_id += 1;
            }
        }
        let Some(step) = gen_step(&mut rng, &mut model) else {
            continue;
        };
        if log {
            eprintln!("step {n}: {step:?}");
        }
        let mut next = applied.clone();
        next.push(step.clone());
        let mut after = model.clone();
        apply(&mut after, &step);
        let lost_ = lost(&step);

        // The state to come back to.
        let mut before_schema: Vec<Vec<String>> = Vec::new();
        for s in &sides {
            before_schema.push(schema_lines(&s.db).await);
        }
        // up
        let mut ups = Vec::new();
        for s in &sides {
            ups.push(
                Migrator::new(&s.db, mig(&next))
                    .up()
                    .await
                    .map_err(|e| e.to_string()),
            );
        }
        if ups.iter().any(|u| u.is_ok() != ups[0].is_ok()) {
            fail!("step {n} {step:?}: up ok/err differs: {ups:?}");
            break;
        }
        if ups[0].is_err() {
            if log {
                eprintln!("  both error: {:?}", ups[0]);
            }
            for (i, s) in sides.iter().enumerate() {
                let now = schema_lines(&s.db).await;
                if now != before_schema[i] {
                    fail!(
                        "step {n} {step:?}: {} schema changed after a failed up{}",
                        s.label,
                        diff(&before_schema[i], &now)
                    );
                }
            }
            continue;
        }
        // schema + data after up
        let mut post: Vec<Vec<String>> = Vec::new();
        for s in &sides {
            post.push(schema_lines(&s.db).await);
            let got = db_data(&s.db, &after, None).await;
            let want = model_data(&after, None);
            if got != want {
                fail!(
                    "step {n} {step:?}: {} data after up{}",
                    s.label,
                    diff(&want, &got)
                );
            }
        }
        if sides.len() == 2 && post[0] != post[1] {
            fail!(
                "step {n} {step:?}: schema differs across dialects after up{}",
                diff(&post[0], &post[1])
            );
        }
        // down(1): schema and data come back
        for (i, s) in sides.iter().enumerate() {
            if let Err(e) = Migrator::new(&s.db, mig(&next)).down(1).await {
                fail!("step {n} {step:?}: {} down failed: {e}", s.label);
                break 'steps;
            }
            let now = schema_lines(&s.db).await;
            if now != before_schema[i] {
                fail!(
                    "step {n} {step:?}: {} schema after down{}",
                    s.label,
                    diff(&before_schema[i], &now)
                );
            }
            let got = db_data(&s.db, &model, lost_.as_ref()).await;
            let want = model_data(&model, lost_.as_ref());
            if got != want {
                fail!(
                    "step {n} {step:?}: {} data after down{}",
                    s.label,
                    diff(&want, &got)
                );
            }
        }
        // up again
        for (i, s) in sides.iter().enumerate() {
            if let Err(e) = Migrator::new(&s.db, mig(&next)).up().await {
                fail!("step {n} {step:?}: {} re-up failed: {e}", s.label);
                break 'steps;
            }
            let now = schema_lines(&s.db).await;
            if now != post[i] {
                fail!(
                    "step {n} {step:?}: {} schema after re-up{}",
                    s.label,
                    diff(&post[i], &now)
                );
            }
            let got = db_data(&s.db, &after, None).await;
            let want = model_data(&after, None);
            if got != want {
                fail!(
                    "step {n} {step:?}: {} data after re-up{}",
                    s.label,
                    diff(&want, &got)
                );
            }
        }
        applied = next;
        model = after;
        if fails.len() >= 8 {
            break;
        }
    }
    assert!(
        fails.is_empty(),
        "seed {seed}: {} mismatches:\n{}",
        fails.len(),
        fails.join("\n")
    );
}
