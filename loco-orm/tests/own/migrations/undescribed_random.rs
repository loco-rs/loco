//! Random migrations of `execute()` and conditional operations: every one rolled back gives the
//! schema and the rows from before it.
//!
//! `LOCO_ORM_SEEDS=1000..2000` runs other seeds than the fixed ones.
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::TableBuilder;
use loco_orm::{Db, Dialect};

use super::common::{pg_database, sqlite};
use super::run;
use super::undescribed::picture;

/// Splitmix64.
struct Random(u64);

impl Random {
    const fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % u64::try_from(n).unwrap()).unwrap()
    }

    fn pick<T: Clone>(&mut self, all: &[T]) -> T {
        all[self.below(all.len())].clone()
    }
}

#[derive(Clone, Debug)]
enum Step {
    Column(String, String),
    DropColumn(String, String),
    Index(String, String, String),
    DropIndex(String, String, String),
    Check(String, usize),
    DropCheck(String, usize),
    Key(String),
    DropKey(String),
    Reference(String),
    DropReference(String),
    Create(String),
    Drop(String),
    RenameColumn(String, String, String),
    RenameTable(String, String),
    Enum(String),
    DropEnum(String),
    RawColumn(String, String),
    RawIndex(String, String, String),
    RawRows(String),
}

fn base(t: &mut TableBuilder) {
    t.id();
    t.string("body").null();
    t.string("a").null();
    t.bigint("owner_id").null();
}

fn check(n: usize) -> (String, String) {
    (format!("ck_{n}"), format!("length(body) < {}", 100 + n))
}

impl Step {
    fn write(&self, s: &mut Schema) {
        match self {
            Self::Column(t, c) => s.add_column_if_not_exists(t, c, |c| {
                c.string().null();
            }),
            Self::DropColumn(t, c) => s.remove_column_with(t, c, |c| {
                c.string().null();
            }),
            Self::Index(t, c, name) => {
                s.add_index(t, c.as_str()).name(name).if_not_exists();
            }
            Self::DropIndex(t, c, name) => {
                s.remove_index(t, c.as_str()).name(name).if_exists();
            }
            Self::Check(t, n) => {
                let (name, sql) = check(*n);
                s.add_check_constraint_if_not_exists(t, &name, &sql);
            }
            Self::DropCheck(t, n) => {
                let (name, sql) = check(*n);
                s.remove_check_constraint_if_exists(t, &name, &sql);
            }
            Self::Key(t) => {
                s.add_foreign_key(t, "owners")
                    .column("owner_id")
                    .if_not_exists();
            }
            Self::DropKey(t) => {
                s.remove_foreign_key(t, "owners")
                    .column("owner_id")
                    .if_exists();
            }
            Self::Reference(t) => {
                s.add_reference(t, "maker_id", "owners")
                    .null()
                    .foreign_key(true)
                    .if_not_exists();
            }
            Self::DropReference(t) => {
                s.remove_reference(t, "maker_id", "owners")
                    .null()
                    .foreign_key(true)
                    .if_exists();
            }
            Self::Create(t) => s.create_table_if_not_exists(t, base),
            Self::Drop(t) => s.drop_table_with_if_exists(t, base),
            Self::RenameColumn(t, a, b) => s.rename_column(t, a, b),
            Self::RenameTable(a, b) => s.rename_table(a, b),
            Self::Enum(name) => s.create_enum(name, ["x", "y"]),
            Self::DropEnum(name) => s.drop_enum_if_exists(name, ["x", "y"]),
            Self::RawColumn(t, c) => s.execute_with_down(
                &format!("ALTER TABLE {t} ADD COLUMN {c} varchar"),
                &format!("ALTER TABLE {t} DROP COLUMN {c}"),
            ),
            Self::RawIndex(t, c, name) => s.execute_with_down(
                &format!("CREATE INDEX {name} ON {t} ({c})"),
                &format!("DROP INDEX {name}"),
            ),
            Self::RawRows(t) => {
                let same = format!("UPDATE {t} SET body = body");
                s.execute_with_down(&same, &same);
            }
        }
    }
}

#[derive(Clone)]
struct Steps(Vec<Step>, bool);

impl Change for Steps {
    fn change(&self, s: &mut Schema) {
        for step in &self.0 {
            step.write(s);
        }
    }
    fn transactional(&self) -> bool {
        self.1
    }
}

/// What a table has, for the steps to make sense.
#[derive(Clone, Debug, Default, PartialEq)]
struct Has {
    columns: BTreeSet<String>,
    indexes: BTreeMap<String, String>,
    checks: BTreeSet<usize>,
    key: bool,
    reference: bool,
}

impl Has {
    fn base() -> Self {
        Self {
            columns: BTreeSet::from(["a".to_owned()]),
            ..Self::default()
        }
    }
}

const TABLES: [(&str, &str); 4] = [
    ("notes", "papers"),
    ("plain", "simple"),
    ("alien", "foreigner"),
    ("extra", "more"),
];

/// A step that is possible on `tables` after `steps` of the same migration, done to them.
fn step(
    r: &mut Random,
    steps: &[Step],
    tables: &mut BTreeMap<String, Has>,
    types: &mut BTreeSet<&'static str>,
) -> Option<Step> {
    let kind = r.below(22);
    let extra = if tables.contains_key("more") {
        "more"
    } else {
        "extra"
    }
    .to_owned();
    match kind {
        0 => {
            tables.entry(extra.clone()).or_insert_with(Has::base);
            return Some(Step::Create(extra));
        }
        1 => {
            if tables.get(&extra).is_some_and(|has| *has != Has::base()) {
                return None;
            }
            tables.remove(&extra);
            return Some(Step::Drop(extra));
        }
        2 => {
            let name = r.pick(&["tint", "mood"]);
            types.insert(name);
            return Some(Step::Enum(name.to_owned()));
        }
        3 => {
            // Undoing the drop of a type that is not there makes it, as in Rails.
            let name = r.pick(&["tint", "mood"]);
            return types.remove(name).then(|| Step::DropEnum(name.to_owned()));
        }
        _ => {}
    }
    let names: Vec<_> = tables.keys().cloned().collect();
    let t = r.pick(&names);
    let c = r.pick(&["a", "b", "c", "d"]).to_owned();
    let index = format!("ix_{}", r.below(4));
    let taken = tables.values().any(|has| has.indexes.contains_key(&index));
    let has = tables.get_mut(&t).unwrap();
    let there = has.columns.contains(&c);
    let used = has.indexes.values().any(|i| *i == c);
    let n = r.below(3);
    // SQLite refuses a plain rebuild after an `execute()` of the same migration.
    let raw = |s: &Step| matches!(s, Step::RawColumn(..) | Step::RawIndex(..));
    let rebuilds = !steps.iter().any(raw);
    Some(match kind {
        4..=6 => {
            has.columns.insert(c.clone());
            Step::Column(t, c)
        }
        7 if there && !used && rebuilds => {
            has.columns.remove(&c);
            Step::DropColumn(t, c)
        }
        8 | 9 if there => {
            if !taken {
                has.indexes.insert(index.clone(), c.clone());
            }
            Step::Index(t, c, index)
        }
        10 => {
            let c = has.indexes.remove(&index).unwrap_or(c);
            Step::DropIndex(t, c, index)
        }
        11 => {
            has.checks.insert(n);
            Step::Check(t, n)
        }
        12 => {
            has.checks.remove(&n);
            Step::DropCheck(t, n)
        }
        13 => {
            has.key = true;
            Step::Key(t)
        }
        14 => {
            has.key = false;
            Step::DropKey(t)
        }
        15 => {
            has.reference = true;
            Step::Reference(t)
        }
        16 => {
            has.reference = false;
            Step::DropReference(t)
        }
        17 if there => {
            let to = r.pick(&["a", "b", "c", "d"]).to_owned();
            if has.columns.contains(&to) {
                return None;
            }
            has.columns.remove(&c);
            has.columns.insert(to.clone());
            for column in has.indexes.values_mut().filter(|i| **i == c) {
                column.clone_from(&to);
            }
            Step::RenameColumn(t, c, to)
        }
        // The index of the reference keeps its name when no migration made the table.
        18 if !(has.reference && ["alien", "foreigner"].contains(&t.as_str())) => {
            let (a, b) = TABLES
                .into_iter()
                .find(|(a, b)| t == *a || t == *b)
                .unwrap();
            let to = if t == a { b } else { a }.to_owned();
            let has = tables.remove(&t).unwrap();
            tables.insert(to.clone(), has);
            Step::RenameTable(t, to)
        }
        19 if !there => {
            has.columns.insert(c.clone());
            Step::RawColumn(t, c)
        }
        20 if there && !taken => {
            has.indexes.insert(index.clone(), c.clone());
            Step::RawIndex(t, c, index)
        }
        21 => Step::RawRows(t),
        _ => return None,
    })
}

fn first(s: &mut Schema) {
    s.create_table("owners", |t| {
        t.id();
    });
    s.create_table("notes", base);
    s.create_table("plain", base);
    s.execute("UPDATE notes SET body = body");
}

/// The columns the tables have are those the steps say.
fn as_said(picture: &BTreeSet<String>, tables: &BTreeMap<String, Has>) -> Result<(), String> {
    for (table, has) in tables {
        for c in ["a", "b", "c", "d"] {
            let start = format!("{table}.{c}: ");
            let there = picture.iter().any(|line| line.starts_with(&start));
            if there != has.columns.contains(c) {
                return Err(format!("{table}.{c} {there}"));
            }
        }
        for (name, c) in &has.indexes {
            let line = format!("{table} index {name} [\"{c}\"] false");
            if !picture.contains(&line) {
                return Err(line);
            }
        }
        let count = |kind: &str| {
            picture
                .iter()
                .filter(|l| l.starts_with(&format!("{table} {kind} ")))
                .count()
        };
        let keys = usize::from(has.key) + usize::from(has.reference);
        if count("key") != keys || count("check") != has.checks.len() {
            return Err(format!("{table} {has:?}"));
        }
    }
    Ok(())
}

async fn one(db: &Db, seed: u64) -> Result<(), String> {
    let mut r = Random(seed);
    let mut tables: BTreeMap<String, Has> = ["notes", "plain", "alien"]
        .map(|t| (t.to_owned(), Has::base()))
        .into();
    let mut migrations = Vec::new();
    let mut types = BTreeSet::new();
    let mut said = vec![tables.clone()];
    for _ in 0..=r.below(5) {
        let wanted = 1 + r.below(6);
        let mut steps = Vec::new();
        while steps.len() < wanted {
            let next = step(&mut r, &steps, &mut tables, &mut types);
            steps.extend(next);
        }
        migrations.push(Steps(steps, r.below(3) > 0));
        said.push(tables.clone());
    }
    let all = || {
        let mut all = Migrations::new().add(1, "first", super::F(first));
        for (version, steps) in (2..).zip(&migrations) {
            all = all.add(version, "random", steps.clone());
        }
        all
    };
    let script = || {
        let all = migrations.iter().zip(2..);
        let all = all.map(|(m, v)| format!("{v} (transaction {}): {:?}\n", m.1, m.0));
        all.collect::<String>()
    };
    let at = |what: String| format!("seed {seed} {:?}: {what}\n{}", db.dialect(), script());

    let key = if db.dialect() == Dialect::Postgres {
        "bigserial PRIMARY KEY"
    } else {
        "INTEGER PRIMARY KEY NOT NULL"
    };
    run(
        db,
        &format!("CREATE TABLE alien (id {key}, body varchar, a varchar, owner_id bigint)"),
    )
    .await;
    Migrator::new(db, all()).up_to(1).await.unwrap();
    run(db, "INSERT INTO owners VALUES (1)").await;
    for table in ["notes", "plain", "alien"] {
        run(
            db,
            &format!("INSERT INTO {table} (body, owner_id) VALUES ('{table}', 1), ('x', NULL)"),
        )
        .await;
    }

    let together = r.below(2) == 0;
    let mut before = vec![picture(db).await];
    for version in (2..).take(migrations.len()) {
        let up = Migrator::new(db, all()).up_to(version).await;
        up.map_err(|e| at(format!("up {version}: {e}")))?;
        let now = picture(db).await;
        as_said(&now, &said[before.len()]).map_err(|e| at(format!("up {version}: {e}")))?;
        before.push(now);
    }
    let last = before.pop().unwrap();
    let steps = u32::try_from(migrations.len()).unwrap();
    let redo = Migrator::new(db, all()).redo(steps).await;
    redo.map_err(|e| at(format!("redo: {e}")))?;
    let same = |what: String, now: BTreeSet<String>, then: &BTreeSet<String>| {
        if now == *then {
            return Ok(());
        }
        let lost: Vec<_> = then.difference(&now).collect();
        let new: Vec<_> = now.difference(then).collect();
        Err(at(format!("{what}: lost {lost:#?}, new {new:#?}")))
    };
    same("redo".to_owned(), picture(db).await, &last)?;
    if together {
        before.truncate(1);
    }
    while let Some(then) = before.pop() {
        let steps = if together { steps } else { 1 };
        let down = Migrator::new(db, all()).down(steps).await;
        down.map_err(|e| at(format!("down to {}: {e}", before.len() + 1)))?;
        same(
            format!("down to {}", before.len() + 1),
            picture(db).await,
            &then,
        )?;
    }
    Ok(())
}

fn seeds() -> Range<u64> {
    std::env::var("LOCO_ORM_SEEDS").map_or(0..30, |given| {
        let (from, to) = given.split_once("..").unwrap();
        from.parse().unwrap()..to.parse().unwrap()
    })
}

/// Every seed, a few at a time. Two migrators of one PostgreSQL database wait for each other, so
/// each group has its own.
async fn all(dialect: Dialect) {
    const AT_ONCE: u64 = 4;
    let mut groups = tokio::task::JoinSet::new();
    for group in 0..AT_ONCE {
        groups.spawn(async move {
            let mut failed = Vec::new();
            let mine = seeds().filter(|seed| seed % AT_ONCE == group);
            if dialect == Dialect::Sqlite {
                for seed in mine {
                    let db = sqlite().await;
                    failed.extend(one(&db, seed).await.err());
                    db.close().await;
                }
            } else if let Some((db, url)) = pg_database(&format!("random_{group}")).await {
                for seed in mine {
                    run(&db, "DROP SCHEMA public CASCADE").await;
                    run(&db, "CREATE SCHEMA public").await;
                    failed.extend(one(&db, seed).await.err());
                }
                db.close().await;
                Db::drop_database_forced(&url).await.unwrap();
            }
            failed
        });
    }
    let failed = groups.join_all().await.concat();
    let few = failed.iter().take(3).cloned().collect::<String>();
    assert!(
        failed.is_empty(),
        "{} of {:?} failed\n{few}",
        failed.len(),
        seeds()
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn rolling_back_gives_what_was_there_on_sqlite() {
    all(Dialect::Sqlite).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn rolling_back_gives_what_was_there_on_postgres() {
    all(Dialect::Postgres).await;
}
