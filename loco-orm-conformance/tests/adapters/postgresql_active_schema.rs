//! `adapters/postgresql/active_schema_test.rb`, the index rows (D2913): the `CREATE INDEX` / `DROP INDEX` text.
//! Rails stubs `execute` to return the SQL; here `Migrator::plan` renders the statement without running it.
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{Direction, Migrations, Migrator};
use loco_orm::prelude::*;
use loco_orm::Dialect;
use loco_orm_conformance::oracle::{check_err, rails_skipped, unchecked};
use loco_orm_conformance::prelude::*;

/// Why Rails' `algorithm: :copy` (an `ArgumentError`) is not asked.
const NO_COPY: &str =
    "an index has one algorithm to choose, the method `concurrently()`; no text names another";

struct People;
impl Change for People {
    fn up(&self, s: &mut Schema) {
        s.create_table("people", |t| {
            t.id();
            t.string("last_name").null();
            t.string("first_name").null();
            t.string("state").null();
        });
    }
}

/// `people` with the index the removal tests name.
struct IndexedPeople;
impl Change for IndexedPeople {
    fn up(&self, s: &mut Schema) {
        People.up(s);
        s.add_index("people", "last_name");
    }
}

struct Step(Box<dyn Fn(&mut Schema) + Send + Sync>);
impl Change for Step {
    fn up(&self, s: &mut Schema) {
        (self.0)(s);
    }
}

/// The statement(s) `f` plans after the `people` table exists.
fn plan(db: &Db, f: impl Fn(&mut Schema) + Send + Sync + 'static) -> loco_orm::Result<Vec<String>> {
    plan_on(
        db,
        Migrations::new()
            .add(1, "people", People)
            .add(2, "step", Step(Box::new(f))),
    )
}

fn plan_indexed(
    db: &Db,
    f: impl Fn(&mut Schema) + Send + Sync + 'static,
) -> loco_orm::Result<Vec<String>> {
    plan_on(
        db,
        Migrations::new()
            .add(1, "people", IndexedPeople)
            .add(2, "step", Step(Box::new(f))),
    )
}

fn plan_on(db: &Db, migrations: Migrations) -> loco_orm::Result<Vec<String>> {
    let all = Migrator::new(db, migrations).plan(Direction::Up, Dialect::Postgres)?;
    let at = all
        .iter()
        .position(|l| l.starts_with("-- 2 "))
        .expect("step header");
    Ok(all[at + 1..].to_vec())
}

macro_rules! idx {
    ($db:expr, $key:expr, |$s:ident| $body:expr) => {
        idx!(plan, $db, $key, |$s| $body)
    };
    ($plan:ident, $db:expr, $key:expr, |$s:ident| $body:expr) => {{
        let sql = $plan($db, |$s: &mut Schema| {
            $body;
        })
        .unwrap();
        let [one] = sql.as_slice() else {
            panic!("expected exactly one statement, got {sql:?}");
        };
        check($key, one);
    }};
}

#[tokio::test]
async fn adapters__postgresql__active_schema__test_add_index() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let db = cx.db();
    idx!(db, "L36", |s| s
        .add_index("people", "last_name")
        .unique()
        .where_("state = 'active'"));
    idx!(db, "L39", |s| s
        .add_index("people", Vec::<&str>::new())
        .unique()
        .expression("lower(last_name)"));
    idx!(db, "L42", |s| s
        .add_index("people", Vec::<&str>::new())
        .unique()
        .expression("last_name varchar_pattern_ops"));
    idx!(db, "L45", |s| s
        .add_index("people", "last_name")
        .concurrently());
    idx!(db, "L48", |s| s
        .add_index("people", "last_name")
        .if_not_exists()
        .concurrently());
    idx!(db, "L51", |s| s
        .add_index("people", ["last_name", "first_name"])
        .desc("last_name")
        .order("first_name", "ASC"));
    idx!(db, "L52", |s| s
        .add_index("people", ["last_name", "first_name"])
        .desc("last_name")
        .order("first_name", "ASC"));
    for method in ["gin", "gist", "hash", "btree"] {
        idx!(db, "L56", |s| s
            .add_index("people", "last_name")
            .using(method));
        idx!(db, "L59", |s| s
            .add_index("people", "last_name")
            .using(method)
            .concurrently());
        idx!(db, "L62", |s| s
            .add_index("people", "last_name")
            .using(method)
            .unique()
            .where_("state = 'active'"));
        idx!(db, "L65", |s| s
            .add_index("people", Vec::<&str>::new())
            .using(method)
            .unique()
            .expression("lower(last_name)"));
    }
    idx!(db, "L69", |s| s
        .add_index("people", "last_name")
        .using("gist")
        .opclass("last_name", "bpchar_pattern_ops"));
    idx!(db, "L72", |s| s
        .add_index("people", ["last_name", "first_name"])
        .order("last_name", "DESC NULLS LAST")
        .order("first_name", "ASC"));
    idx!(db, "L75", |s| s
        .add_index("people", "last_name")
        .order_all("NULLS FIRST"));
    idx!(db, "L78", |s| s
        .add_index("people", "last_name")
        .if_not_exists());
    idx!(db, "L82", |s| s
        .add_index("people", "last_name")
        .nulls_not_distinct());
    unchecked("L85", &["assert_raises"], NO_COPY);
}

#[tokio::test]
async fn adapters__postgresql__active_schema__test_remove_index() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let db = cx.db();
    idx!(plan_indexed, db, "L97", |s| s
        .remove_index("people", "last_name")
        .name("index_people_on_last_name")
        .concurrently());
    unchecked("L99", &["assert_raises"], NO_COPY);
}

#[tokio::test]
async fn adapters__postgresql__active_schema__test_remove_index_when_name_is_specified() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let db = cx.db();
    idx!(plan_indexed, db, "L108", |s| s
        .remove_index("people", "last_name")
        .name("index_people_on_last_name")
        .concurrently());
}
