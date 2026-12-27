//! The types that only PostgreSQL has: what doctor says of a field that does not fit, and the file of a seed.

use loco_orm::{
    pg::{
        BitString, Box2D, Cidr, Circle, Citext, Hstore, HstoreArray, Inet, Infinitable,
        IntervalArray, IntervalText, LSeg, Line, Ltree, MacAddr, Money, Oid, Path, PgInterval,
        PgMultirange, PgNumeric, PgRange, Point, Polygon, Tsvector, Xml,
    },
    raw,
};
use loco_rs::{
    boot::{create_app, BootResult, StartMode},
    db,
    describe::Models,
    doctor::{run_all, CheckStatus, Resource},
};

use super::*;

/// `gap` and `kinds` are columns of a type that no text is written to.
#[model(table_name = "pg_spans")]
pub struct Loose {
    pub id: Id<Loose>,
    pub name: String,
    pub gap: String,
    pub kinds: Vec<String>,
    pub days: Option<String>,
}

#[model(table_name = "pg_spans")]
#[derive(serde::Serialize, Deserialize)]
pub struct Span {
    pub id: Id<Span>,
    pub name: String,
    pub gap: PgInterval,
    pub kinds: Vec<Inet>,
    pub days: Option<PgRange<Date>>,
}

/// As `Loose`, on SQLite.
#[model(table_name = "pg_spans")]
pub struct Written {
    pub id: Id<Written>,
    pub at: String,
}

struct App;

impl Hooks for App {
    fn app_name() -> &'static str {
        "pg_types"
    }

    async fn boot(
        mode: StartMode,
        environment: &Environment,
        config: Config,
    ) -> Result<BootResult> {
        create_app::<Self>(mode, environment, config).await
    }

    fn routes(_routes: &mut RouteSet) {}

    fn models(models: &mut Models) {
        models.register::<Loose>().register::<Span>();
    }
}

async fn run(db: &Db, sql: &str) {
    raw::execute(sql).run().on(db).await.unwrap();
}

#[tokio::test]
async fn doctor_names_a_field_that_does_not_fit_its_column() {
    let Some(test_db) = TestDb::new(Dialect::Postgres).await else {
        eprintln!("skipping Postgres: ORM_PG_URL is not set");
        return;
    };
    let boot = create_app::<App>(StartMode::ServerOnly, &Environment::Test, test_db.config());
    let ctx = boot.await.unwrap().app_context;
    run(
        &ctx.db,
        "CREATE TABLE pg_spans (id BIGSERIAL PRIMARY KEY, name VARCHAR(20) NOT NULL, gap INTERVAL NOT NULL, \
         kinds INET[] NOT NULL, days DATERANGE)",
    )
    .await;
    let mut checks = run_all::<App>(&ctx, true).await.unwrap();
    let check = checks.remove(&Resource::Schema).unwrap();
    assert_eq!(check.status, CheckStatus::NotOk, "{check}");
    let said = check.description.unwrap();
    let said: Vec<&str> = said.lines().map(str::trim).collect();
    assert_eq!(said.len(), 3, "{said:#?}");
    for (line, (column, field, ty)) in said.iter().zip([
        ("gap", "text", "interval"),
        ("kinds", "text[]", "inet[]"),
        ("days", "text", "daterange"),
    ]) {
        let start = format!(
            "`Loose.{column}`: the model's field is of the type `{field}`, the column of the type `{ty}`"
        );
        assert!(line.starts_with(&start), "{line}");
    }
    ctx.db.close().await;
    test_db.drop_db().await;
}

/// SQLite reads back what it is given, whatever the type of the column.
#[tokio::test]
async fn doctor_leaves_the_types_of_sqlite_alone() {
    let Some(test_db) = TestDb::new(Dialect::Sqlite).await else {
        return;
    };
    struct App;
    impl Hooks for App {
        fn app_name() -> &'static str {
            "pg_types"
        }
        async fn boot(mode: StartMode, env: &Environment, config: Config) -> Result<BootResult> {
            create_app::<Self>(mode, env, config).await
        }
        fn routes(_routes: &mut RouteSet) {}
        fn models(models: &mut Models) {
            models.register::<Written>();
        }
    }
    let boot = create_app::<App>(StartMode::ServerOnly, &Environment::Test, test_db.config());
    let ctx = boot.await.unwrap().app_context;
    run(
        &ctx.db,
        "CREATE TABLE pg_spans (id INTEGER PRIMARY KEY, at DATETIME NOT NULL)",
    )
    .await;
    let mut checks = run_all::<App>(&ctx, true).await.unwrap();
    let check = checks.remove(&Resource::Schema).unwrap();
    assert_eq!(check.status, CheckStatus::Ok, "{check}");
    ctx.db.close().await;
    test_db.drop_db().await;
}

#[model(table_name = "pg_kept")]
#[derive(serde::Serialize, Deserialize)]
pub struct Kept {
    pub id: Id<Kept>,
    pub gap: Option<PgInterval>,
    pub gap_text: Option<IntervalText>,
    pub gaps: Option<Vec<PgInterval>>,
    pub gaps_or_null: Option<IntervalArray>,
    pub point: Option<Point>,
    pub points: Option<Vec<Point>>,
    pub line: Option<Line>,
    pub lseg: Option<LSeg>,
    pub rect: Option<Box2D>,
    pub rects: Option<Vec<Box2D>>,
    pub path: Option<Path>,
    pub polygon: Option<Polygon>,
    pub circle: Option<Circle>,
    pub inet: Option<Inet>,
    pub cidr: Option<Cidr>,
    pub mac: Option<MacAddr>,
    pub money: Option<Money>,
    pub oid: Option<Oid>,
    pub number: Option<PgNumeric>,
    pub bits: Option<BitString>,
    pub citext: Option<Citext>,
    pub vector: Option<Tsvector>,
    pub xml: Option<Xml>,
    pub tree: Option<Ltree>,
    pub store: Option<Hstore>,
    pub stores: Option<HstoreArray>,
    pub ints: Option<PgRange<i32>>,
    pub times: Option<PgRange<Timestamp>>,
    pub ranges: Option<Vec<PgRange<i32>>>,
    pub many: Option<PgMultirange<i32>>,
    pub ends: Option<Infinitable<Date>>,
    pub until: Option<Infinitable<Timestamp>>,
}

fn full() -> loco_orm::write::Build<Kept> {
    let moment = "2025-03-01T10:11:12.123456Z".parse::<Timestamp>().unwrap();
    let store = Hstore::new().with("a \"b\"", "1").with_null("c");
    let rect = "(1,1),(0,0)".parse::<Box2D>().ok();
    Kept::new()
        .set(Kept::gap, PgInterval::new(-14, 3, -5_500_001))
        .set(Kept::gap_text, IntervalText::new("P1Y2DT3S"))
        .set(Kept::gaps, vec![PgInterval::days(1), PgInterval::hours(24)])
        .set(
            Kept::gaps_or_null,
            IntervalArray(vec![Some(PgInterval::months(1)), None]),
        )
        .set(Kept::point, Point::new(0.1, -2.0))
        .set(Kept::points, vec![Point::new(1.0, 2.0)])
        .set(Kept::line, "{1,2,3}".parse::<Line>().ok())
        .set(Kept::lseg, "[(0,0),(1,1)]".parse::<LSeg>().ok())
        .set(Kept::rects, rect.map(|rect| vec![rect, rect]))
        .set(Kept::rect, rect)
        .set(Kept::path, "[(0,0),(1,1)]".parse::<Path>().ok())
        .set(Kept::polygon, "((0,0),(1,1))".parse::<Polygon>().ok())
        .set(Kept::circle, "<(1,2),3>".parse::<Circle>().ok())
        .set(Kept::inet, "10.0.0.1/8".parse::<Inet>().ok())
        .set(Kept::cidr, "10.0.0.0/8".parse::<Cidr>().ok())
        .set(Kept::mac, "08:00:2b:01:02:03".parse::<MacAddr>().ok())
        .set(Kept::money, Money("1234.50".parse().unwrap()))
        .set(Kept::oid, Oid(u32::MAX))
        .set(Kept::number, PgNumeric::NaN)
        .set(Kept::bits, BitString::parse("0101"))
        .set(Kept::citext, Citext::new("Ann"))
        .set(Kept::vector, Tsvector::new("'a':1 'b'"))
        .set(Kept::xml, Xml::new("<a>é</a>"))
        .set(Kept::tree, Ltree::parse("a.b"))
        .set(Kept::stores, HstoreArray(vec![Some(store.clone()), None]))
        .set(Kept::store, store)
        .set(Kept::ints, PgRange::from(1..5))
        .set(Kept::times, PgRange::from(moment..))
        .set(Kept::ranges, vec![PgRange::from(1..5), PgRange::Empty])
        .set(Kept::many, PgMultirange::from_iter([1..3, 5..7]))
        .set(Kept::ends, Infinitable::Infinity)
        .set(Kept::until, Infinitable::Finite(moment))
}

#[tokio::test]
async fn a_dump_and_a_seed_keep_the_values() {
    let Some(test_db) = TestDb::new(Dialect::Postgres).await else {
        eprintln!("skipping Postgres: ORM_PG_URL is not set");
        return;
    };
    let clock = loco_rs::clock::Clock::system();
    let db = db::connect(&test_db.config().database, &clock)
        .await
        .unwrap();
    for sql in [
        "CREATE EXTENSION citext",
        "CREATE EXTENSION hstore",
        "CREATE EXTENSION ltree",
        "CREATE TABLE pg_kept (id BIGSERIAL PRIMARY KEY, gap INTERVAL, gap_text INTERVAL, gaps INTERVAL[], \
         gaps_or_null INTERVAL[], point POINT, points POINT[], line LINE, lseg LSEG, rect BOX, rects BOX[], \
         path PATH, polygon POLYGON, circle CIRCLE, inet INET, cidr CIDR, mac MACADDR, money MONEY, oid OID, \
         number NUMERIC, bits VARBIT, citext CITEXT, vector TSVECTOR, xml XML, tree LTREE, store HSTORE, \
         stores HSTORE[], ints INT4RANGE, times TSTZRANGE, ranges INT4RANGE[], many INT4MULTIRANGE, \
         ends DATE, until TIMESTAMPTZ)",
    ] {
        run(&db, sql).await;
    }
    full().create().on(&db).await.unwrap();
    Kept::new().create().on(&db).await.unwrap();
    let rows = async || Kept::query().order(Kept::id).all().on(&db).await.unwrap();
    let before = rows().await;

    let folder = tree_fs::TreeBuilder::default().drop(true).create().unwrap();
    let path = folder.root.join("rows.yaml");
    db::dump::<Kept>(&db, &path).await.unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("gap: P-1Y-2M3DT-5.500001S"), "{text}");
    run(&db, "DELETE FROM pg_kept").await;
    db::seed::<Kept>(&db, &path).await.unwrap();
    assert_eq!(rows().await, before);

    // The API of an app gives and takes the same.
    let json = serde_json::to_string(&before).unwrap();
    assert_eq!(serde_json::from_str::<Vec<Kept>>(&json).unwrap(), before);
    db.close().await;
    test_db.drop_db().await;
}
