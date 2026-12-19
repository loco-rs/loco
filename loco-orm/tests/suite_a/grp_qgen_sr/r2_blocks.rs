//! R2: blocks that choose what runs in each direction — `reversible`, `up_only` and
//! `revert_migration` — recorded, planned, nested in `revert`, and run up and down on
//! SQLite and (with `ORM_PG_URL`) Postgres.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use super::common;

use common::{dbs, snapshot, UpDown, F};
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{Migrator, RecordedOp};
use loco_orm::{raw, Db, Error};

fn base(s: &mut Schema) {
    s.create_table("horses", |t| {
        t.id();
        t.text("name").null();
    });
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
}

/// The statements of migration 2 (`op`) after `base`, going up.
fn plan(op: impl Change) -> Vec<String> {
    let rt = runtime();
    let db = rt.block_on(common::sqlite());
    let all = Migrator::new(&db, common::two(F(base), op))
        .plan(Direction::Up, Dialect::Postgres)
        .unwrap();
    let at = all.iter().position(|l| l == "-- 2 op").unwrap();
    all[at + 1..].to_vec()
}

/// The statements of migration 2 (`op`) going down, once applied.
fn plan_down(op: impl Change) -> Result<Vec<String>, Error> {
    plan_down_after(F(base), op)
}

/// `plan_down`, after `first` instead of `base`.
fn plan_down_after(first: impl Change, op: impl Change) -> Result<Vec<String>, Error> {
    let rt = runtime();
    let db = rt.block_on(common::sqlite());
    let m = Migrator::new(&db, common::two(first, op));
    rt.block_on(m.up()).unwrap();
    let all = m.plan(Direction::Down, Dialect::Postgres)?;
    let at = all.iter().position(|l| l == "-- 1 base").unwrap();
    Ok(all[1..at].to_vec())
}

fn recorded(f: impl FnOnce(&mut Schema)) -> Vec<RecordedOp> {
    let mut s = Schema::new();
    f(&mut s);
    s.recorded()
}

fn exec(sql: &str) -> RecordedOp {
    let mut s = Schema::new();
    s.execute(sql);
    s.recorded().remove(0)
}

const MARK: &str = "UPDATE horses SET name = 'up'";
const UNMARK: &str = "UPDATE horses SET name = 'down'";

fn marks(s: &mut Schema) {
    s.reversible(|dir| {
        dir.up(|s| s.execute(MARK));
        dir.down(|s| s.execute(UNMARK));
    });
}

// ---------------------------------------------------------------------------
// reversible

#[test]
fn reversible_runs_each_block_in_its_direction() {
    assert_eq!(plan(F(marks)), [MARK]);
    assert_eq!(plan_down(F(marks)).unwrap(), [UNMARK]);
    assert_eq!(
        recorded(marks),
        [RecordedOp::Reversible {
            up: vec![exec(MARK)],
            down: vec![exec(UNMARK)],
        }]
    );
    let mut s = Schema::new();
    marks(&mut s);
    assert_eq!(s.operations(), [format!("reversible (execute {MARK})")]);
}

#[test]
fn reverted_reversible_swaps_its_blocks() {
    let mut s = Schema::new();
    s.revert(marks);
    assert_eq!(
        s.recorded(),
        [RecordedOp::Reversible {
            up: vec![exec(UNMARK)],
            down: vec![exec(MARK)],
        }]
    );
    let nested: fn(&mut Schema) = |s| s.revert(|s| s.revert(marks));
    assert_eq!(plan(F(nested)), [MARK]);
    let reverted: fn(&mut Schema) = |s| s.revert(marks);
    assert_eq!(plan(F(reverted)), [UNMARK]);
    assert_eq!(plan_down(F(reverted)).unwrap(), [MARK]);
}

#[test]
fn reversible_with_one_block_has_nothing_to_run_the_other_way() {
    let up: fn(&mut Schema) = |s| s.reversible(|dir| dir.up(|s| s.execute(MARK)));
    assert_eq!(plan(F(up)), [MARK]);
    assert!(plan_down(F(up)).unwrap().is_empty());
}

#[test]
fn irreversible_operation_inside_a_block_fails_that_direction() {
    let down_drops: fn(&mut Schema) = |s| {
        s.reversible(|dir| {
            dir.up(|s| s.execute(MARK));
            dir.down(|s| s.revert(|s| s.drop_table("horses")));
        });
    };
    // The error names the block; its down block has the operation with no inverse.
    let err = plan_down(F(down_drops)).unwrap_err();
    assert!(
        matches!(&err, Error::Irreversible { operation, .. } if operation == &format!("reversible (execute {MARK})")),
        "{err:?}"
    );
    // In the up block it fails going up, naming the operation.
    let up_drops: fn(&mut Schema) = |s| {
        s.reversible(|dir| dir.up(|s| s.revert(|s| s.drop_table("horses"))));
    };
    let rt = runtime();
    let db = rt.block_on(common::sqlite());
    let err = rt
        .block_on(Migrator::new(&db, common::two(F(base), F(up_drops))).up())
        .unwrap_err();
    assert!(
        matches!(&err, Error::Irreversible { operation, .. } if operation == "drop_table horses"),
        "{err:?}"
    );
}

#[test]
fn dialect_only_operation_inside_a_block_is_a_configuration_error() {
    let rt = runtime();
    let db = rt.block_on(common::sqlite());
    let on: fn(&mut Schema) = |s| {
        s.reversible(|dir| dir.up(|s| s.on(Dialect::Postgres, |s| s.execute(MARK))));
    };
    let err = Migrator::new(&db, common::two(F(base), F(on)))
        .plan(Direction::Up, Dialect::Postgres)
        .unwrap_err();
    assert!(
        matches!(&err, Error::Configuration(m) if m.contains("reversible: `on(dialect, ..)` inside the block")),
        "{err:?}"
    );
    // The other way round is fine.
    let outside: fn(&mut Schema) = |s| s.on(Dialect::Postgres, marks);
    assert_eq!(plan(F(outside)), [MARK]);
}

// ---------------------------------------------------------------------------
// up_only

fn oldie(s: &mut Schema) {
    s.add_column("horses", "oldie", |c| {
        c.integer().default(0);
    });
    s.up_only(|s| s.execute("UPDATE horses SET oldie = 1"));
}

#[test]
fn up_only_runs_going_up_only() {
    assert_eq!(
        plan(F(oldie)),
        [
            r#"ALTER TABLE "horses" ADD COLUMN "oldie" integer DEFAULT 0 NOT NULL"#,
            "UPDATE horses SET oldie = 1",
        ]
    );
    assert_eq!(
        plan_down(F(oldie)).unwrap(),
        [r#"ALTER TABLE "horses" DROP COLUMN "oldie""#]
    );
    let ops = recorded(oldie);
    assert_eq!(
        ops.get(1),
        Some(&RecordedOp::UpOnlyBlock(vec![exec(
            "UPDATE horses SET oldie = 1"
        )]))
    );
    let mut s = Schema::new();
    s.revert(|s| s.up_only(|s| s.execute(MARK)));
    assert_eq!(
        s.recorded(),
        [RecordedOp::Reversible {
            up: vec![],
            down: vec![exec(MARK)],
        }]
    );
}

async fn names(db: &Db) -> Vec<i64> {
    let rows: Vec<(i64,)> = raw::query("SELECT oldie FROM horses ORDER BY id")
        .all()
        .on(db)
        .await
        .unwrap();
    rows.into_iter().map(|(v,)| v).collect()
}

#[tokio::test]
async fn up_only_backfills_existing_rows() {
    for db in dbs("r2_up_only").await {
        let m = Migrator::new(&db, common::two(F(base), F(oldie)));
        m.up_to(1).await.unwrap();
        let before = snapshot(&db).await;
        raw::execute("INSERT INTO horses (name) VALUES ('old')")
            .run()
            .on(&db)
            .await
            .unwrap();
        m.up().await.unwrap();
        raw::execute("INSERT INTO horses (name) VALUES ('new')")
            .run()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(names(&db).await, [1, 0]);
        m.down(1).await.unwrap();
        assert_eq!(snapshot(&db).await, before);
    }
}

// ---------------------------------------------------------------------------
// revert_migration

fn horses(s: &mut Schema) {
    s.create_table("ponies", |t| {
        t.id();
        t.text("content").null();
    });
}

fn drop_horses(s: &mut Schema) {
    s.drop_table("ponies");
}

/// `revert Legacy`: a migration with a hand-written `down`.
struct RevertLegacy;
impl Change for RevertLegacy {
    fn change(&self, s: &mut Schema) {
        s.revert_migration(&UpDown(horses, drop_horses));
    }
}

/// `revert Invertible`: a `change` migration.
struct RevertChange;
impl Change for RevertChange {
    fn change(&self, s: &mut Schema) {
        s.revert_migration(&F(horses));
    }
}

/// `revert { revert Invertible }`.
struct NestedRevert;
impl Change for NestedRevert {
    fn change(&self, s: &mut Schema) {
        s.revert(|s| s.revert_migration(&F(horses)));
    }
}

const CREATE: &str = r#"CREATE TABLE "ponies" ( "id" bigserial PRIMARY KEY, "content" text )"#;
const DROP: &str = r#"DROP TABLE "ponies""#;

#[test]
fn revert_migration_runs_its_down_then_its_up() {
    // Planning runs no statement, so `ponies` need not exist for the drop.
    assert_eq!(plan(RevertChange), [DROP]);
    assert_eq!(plan(RevertLegacy), [DROP]);
    assert_eq!(plan(NestedRevert), [CREATE]);
    // Going down runs the migrations first, so `ponies` must exist for the drop.
    let ponies = || {
        F(|s| {
            base(s);
            horses(s);
        })
    };
    assert_eq!(plan_down_after(ponies(), RevertChange).unwrap(), [CREATE]);
    assert_eq!(plan_down_after(ponies(), RevertLegacy).unwrap(), [CREATE]);
    assert_eq!(plan_down(NestedRevert).unwrap(), [DROP]);
}

#[test]
fn revert_migration_records_its_down() {
    // A `change` migration's operations, inverted one by one, as `revert` records.
    let ops = recorded(|s| s.revert_migration(&F(horses)));
    assert!(
        matches!(ops.as_slice(), [RecordedOp::DropTable { name, .. }] if name == "ponies"),
        "{ops:?}"
    );
    // A hand-written `down` with no inverse: one `Reversible` of `down` and `up`.
    let ops = recorded(|s| s.revert_migration(&UpDown(horses, drop_horses)));
    let [RecordedOp::Reversible { up, down }] = ops.as_slice() else {
        panic!("{ops:?}");
    };
    assert!(matches!(up.as_slice(), [RecordedOp::DropTable { .. }]));
    assert!(matches!(down.as_slice(), [RecordedOp::CreateTable(_)]));
}

#[tokio::test]
async fn revert_migration_round_trips() {
    for db in dbs("r2_revert_migration").await {
        let m = Migrator::new(
            &db,
            Migrations::new()
                .add(1, "base", F(base))
                .add(2, "ponies", F(horses))
                .add(3, "revert_legacy", RevertLegacy)
                .add(4, "ponies_again", F(horses))
                .add(5, "revert_change", RevertChange),
        );
        m.up_to(1).await.unwrap();
        let without = snapshot(&db).await;
        m.up_to(2).await.unwrap();
        let with = snapshot(&db).await;
        m.up_to(3).await.unwrap();
        assert_eq!(snapshot(&db).await, without);
        m.up().await.unwrap();
        assert_eq!(snapshot(&db).await, without);
        m.down(1).await.unwrap();
        assert_eq!(snapshot(&db).await, with);
        m.down_to(2).await.unwrap();
        assert_eq!(snapshot(&db).await, with);
    }
}

// The guide's example (docs/guide/migrations.md §4.3), verbatim.
struct GuideBlocks;
impl Change for GuideBlocks {
    fn change(&self, s: &mut Schema) {
        s.add_column("horses", "state", |c| {
            c.string().null();
        });
        s.reversible(|dir| {
            dir.up(|s| s.execute("UPDATE horses SET state = 'active'"));
            dir.down(|s| s.execute("UPDATE horses SET name = state"));
        });
        s.up_only(|s| s.execute("UPDATE horses SET name = 'migrated'"));
        s.revert_migration(&AddPonies);
    }
}

struct AddPonies;
impl Change for AddPonies {
    fn change(&self, s: &mut Schema) {
        s.create_table("ponies", |t| {
            t.id();
        });
    }
}

#[tokio::test]
async fn guide_blocks_example() {
    for db in dbs("r2_guide_blocks").await {
        let m = Migrator::new(
            &db,
            Migrations::new()
                .add(1, "base", F(base))
                .add(2, "ponies", AddPonies)
                .add(3, "guide", GuideBlocks),
        );
        m.up_to(2).await.unwrap();
        let before = snapshot(&db).await;
        raw::execute("INSERT INTO horses (name) VALUES ('a')")
            .run()
            .on(&db)
            .await
            .unwrap();
        m.up().await.unwrap();
        let rows: Vec<(String, String)> = raw::query("SELECT name, state FROM horses")
            .all()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(rows, [("migrated".to_owned(), "active".to_owned())]);
        m.down(1).await.unwrap();
        assert_eq!(snapshot(&db).await, before);
        let rows: Vec<(String,)> = raw::query("SELECT name FROM horses")
            .all()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(rows, [("active".to_owned(),)]);
    }
}
