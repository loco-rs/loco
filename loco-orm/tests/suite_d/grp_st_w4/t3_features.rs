//! Single-table inheritance, second pass (unit T3, D126): a subtype's `type IN (..)` reaches
//! the join and the preload of an association to it (not only `related`), `Query::widen` reads
//! a subtype's query as its base (Rails `Post.where(..).or(SpecialPost.all)`), and
//! `Query::create`, `insert_all` and `upsert` write the subtype's discriminator. SQL
//! snapshots for SQLite and Postgres; the behaviour runs against SQLite always and Postgres
//! when `ORM_PG_URL` is set. `docs/guide/querying.md` §61 is `guide_sti_associations`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[db_enum]
pub enum Kind {
    #[stored("Hound")]
    Hound,
    #[stored("Mutt")]
    Mutt,
}

#[model(table_name = "t3_beasts", sti(column = kind))]
pub struct Beast {
    pub id: Id<Beast>,
    pub kind: Option<Kind>,
    pub name: String,
    pub keeper_id: Option<Id<Keeper>>,
}

#[model(table_name = "t3_beasts", sti(column = kind, kinds = [Kind::Hound], within = [Beast, Loud]))]
#[belongs_to(keeper: Keeper)]
pub struct Hound {
    pub id: Id<Hound>,
    pub kind: Kind,
    pub name: String,
    pub keeper_id: Option<Id<Keeper>>,
}

#[model(table_name = "t3_beasts", sti(column = kind, kinds = [Kind::Mutt], within = [Beast]))]
pub struct Mutt {
    pub id: Id<Mutt>,
    pub kind: Kind,
    pub name: String,
    pub keeper_id: Option<Id<Keeper>>,
}

/// A base with a default scope: `widen::<Loud>()` keeps it.
#[model(table_name = "t3_beasts", default_scope = not_quiet, sti(column = kind))]
pub struct Loud {
    pub id: Id<Loud>,
    pub kind: Option<Kind>,
    pub name: String,
    pub keeper_id: Option<Id<Keeper>>,
}

fn not_quiet(q: Query<Loud>) -> Query<Loud> {
    q.filter(Loud::name.ne("Quiet"))
}

// A hand-written `StiWithin` to a model over another table is the one way to reach the
// run-time check.
impl loco_orm::StiWithin<Keeper> for Mutt {}

#[model(table_name = "t3_keepers")]
#[has_many(hounds: Hound, foreign_key = keeper_id)]
#[has_many(beasts: Beast, foreign_key = keeper_id)]
#[has_many(louds: Loud, foreign_key = keeper_id)]
pub struct Keeper {
    pub id: Id<Keeper>,
    pub name: String,
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE t3_keepers (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE t3_beasts (id INTEGER PRIMARY KEY AUTOINCREMENT, kind TEXT, \
     name TEXT NOT NULL, keeper_id INTEGER)",
];

const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS t3_beasts",
    "DROP TABLE IF EXISTS t3_keepers",
    "CREATE TABLE t3_keepers (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE t3_beasts (id bigserial PRIMARY KEY, kind text, name text NOT NULL, \
     keeper_id bigint)",
];

fn sql<F>(build: F) -> [String; 2]
where
    F: Fn(Dialect) -> Result<String>,
{
    [Dialect::Sqlite, Dialect::Postgres].map(|d| match build(d) {
        Ok(text) => text,
        Err(other) => format!("error: {other}"),
    })
}

#[track_caller]
fn snap<F>(name: &str, build: F, sqlite: &str, postgres: &str)
where
    F: Fn(Dialect) -> Result<String>,
{
    let [s, p] = sql(build);
    assert!(
        s == sqlite && p == postgres,
        "{name}\n  sqlite:   {s}\n  postgres: {p}"
    );
}

#[test]
fn a_join_to_a_subtype_carries_its_type_condition() {
    // Rails: `Keeper.joins(:hounds)` is `INNER JOIN beasts ON .. AND beasts.kind = 'Hound'`.
    snap(
        "join",
        |d| {
            Keeper::query()
                .joins(Keeper::hounds)
                .select(Keeper::id)
                .to_sql(d)
        },
        r#"SELECT "t3_keepers"."id" FROM "t3_keepers" INNER JOIN "t3_beasts" ON "t3_beasts"."keeper_id" = "t3_keepers"."id" AND "t3_beasts"."kind" = ?"#,
        r#"SELECT "t3_keepers"."id" FROM "t3_keepers" INNER JOIN "t3_beasts" ON "t3_beasts"."keeper_id" = "t3_keepers"."id" AND "t3_beasts"."kind" = $1"#,
    );
}

#[test]
fn widen_reads_a_subtype_query_as_its_base() {
    // Rails: `Beast.where(id: 1).or(Hound.all)`.
    snap(
        "widen",
        |d| {
            Beast::query()
                .filter(Beast::id.eq(Id::<Beast>::new(1)))
                .or(Hound::query().widen::<Beast>())
                .select(Beast::id)
                .to_sql(d)
        },
        r#"SELECT "t3_beasts"."id" FROM "t3_beasts" WHERE ("t3_beasts"."id" = ? OR "t3_beasts"."kind" = ?)"#,
        r#"SELECT "t3_beasts"."id" FROM "t3_beasts" WHERE ("t3_beasts"."id" = $1 OR "t3_beasts"."kind" = $2)"#,
    );
}

#[tokio::test]
async fn widen_to_another_table_is_a_configuration_error() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    seed(&db, &SQLITE_DDL).await?;
    let outcome = Mutt::query().widen::<Keeper>().all().on(&db).await;
    assert!(
        matches!(outcome, Err(Error::Configuration(_))),
        "{outcome:?}"
    );
    Ok(())
}

async fn seed(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    Ok(())
}

/// `keeper.hounds` through a join, a preload and `related` all read only the subtype.
async fn guide_sti_associations(db: &Db) -> Result<()> {
    let ann = Keeper::new()
        .set(Keeper::name, "Ann")
        .create()
        .on(db)
        .await?;
    let bob = Keeper::new()
        .set(Keeper::name, "Bob")
        .create()
        .on(db)
        .await?;
    Hound::new()
        .set(Hound::name, "Rex")
        .set(Hound::keeper_id, ann.id)
        .create()
        .on(db)
        .await?;
    Mutt::new()
        .set(Mutt::name, "Mix")
        .set(Mutt::keeper_id, ann.id)
        .create()
        .on(db)
        .await?;
    Hound::new()
        .set(Hound::name, "Fido")
        .set(Hound::keeper_id, bob.id)
        .create()
        .on(db)
        .await?;

    // The preload of the subtype association skips the sibling's row.
    let keepers = Keeper::query()
        .includes(Keeper::hounds)
        .order(Keeper::id)
        .all()
        .on(db)
        .await?;
    assert_eq!(keepers[0].hounds().len(), 1);
    assert_eq!(keepers[0].hounds()[0].name, "Rex");
    // The base association still sees both.
    let keepers = Keeper::query()
        .includes(Keeper::beasts)
        .order(Keeper::id)
        .all()
        .on(db)
        .await?;
    assert_eq!(keepers[0].beasts().len(), 2);
    // A join counts only the subtype's rows.
    let joined = Keeper::query().joins(Keeper::hounds).count().on(db).await?;
    assert_eq!(joined, 2);
    Ok(())
}

/// `Query::create`, `insert_all` and `upsert` write the subtype's discriminator; a query
/// of a subtype read as the base joins the base's query with `or`.
async fn guide_sti_writes(pool: &Db) -> Result<()> {
    let tx = pool.begin().await?;
    let db = &tx;
    let made = Hound::query()
        .create(Hound::new().set(Hound::name, "Via query"))
        .on(db)
        .await?;
    assert_eq!(made.kind, Kind::Hound);
    Mutt::insert_all([Mutt::new().set(Mutt::name, "Bulk")])
        .run()
        .on(db)
        .await?;
    Hound::upsert(
        Hound::new()
            .set(Hound::id, Id::new(900))
            .set(Hound::name, "Upserted"),
    )
    .on_conflict(Hound::id)
    .update_all_columns()
    .run()
    .on(db)
    .await?;
    let bulk = Mutt::query()
        .filter(Mutt::name.eq("Bulk"))
        .sole()
        .on(db)
        .await?;
    assert_eq!(bulk.kind, Kind::Mutt);
    let upserted = Hound::find(Id::new(900)).on(db).await?;
    assert_eq!(upserted.kind, Kind::Hound);

    // `widen` keeps the target's default scope: `Loud` hides the hound named "Quiet".
    Hound::new()
        .set(Hound::name, "Quiet")
        .create()
        .on(db)
        .await?;
    assert_eq!(
        Hound::query()
            .filter(Hound::name.eq("Quiet"))
            .count()
            .on(db)
            .await?,
        1
    );
    let loud = Hound::query().widen::<Loud>().all().on(db).await?;
    assert!(loud.iter().all(|b| b.name != "Quiet"));

    let ids: Vec<i64> = Beast::query()
        .filter(Beast::id.eq(Id::<Beast>::new(made.id.into_inner())))
        .or(Mutt::query().widen::<Beast>())
        .order(Beast::id.asc())
        .all()
        .on(db)
        .await?
        .iter()
        .map(|b| b.id.into_inner())
        .collect();
    // The earlier `Mix` is a `Mutt` too; the id filter adds the hound made through the query.
    assert_eq!(ids, vec![2, made.id.into_inner(), bulk.id.into_inner()]);
    tx.commit().await?;
    Ok(())
}

/// `Loud.unscoped { Keeper.joins(:louds) }` (Rails, `sti-unscoped-block`): `join_unscoped`,
/// `related_unscoped` and `Include::unscoped` read the association without the target's
/// default scope (`name != 'Quiet'`).
async fn unscoped_association(db: &Db) -> Result<()> {
    let tx = db.begin().await?;
    let keeper = Keeper::query()
        .create(Keeper::new().set(Keeper::name, "K"))
        .on(&tx)
        .await?;
    Loud::unscoped()
        .create(
            Loud::new()
                .set(Loud::name, "Quiet")
                .set(Loud::keeper_id, Some(keeper.id)),
        )
        .on(&tx)
        .await?;
    assert!(Keeper::filter(Keeper::id.eq(keeper.id))
        .joins(Keeper::louds)
        .first()
        .on(&tx)
        .await?
        .is_none());
    assert!(Keeper::filter(Keeper::id.eq(keeper.id))
        .join_unscoped(Keeper::louds)
        .first()
        .on(&tx)
        .await?
        .is_some());
    assert!(keeper
        .related(Keeper::louds)
        .all()
        .on(&tx)
        .await?
        .is_empty());
    assert_eq!(
        keeper
            .related_unscoped(Keeper::louds)
            .all()
            .on(&tx)
            .await?
            .len(),
        1
    );
    let kept = Keeper::filter(Keeper::id.eq(keeper.id))
        .includes(Keeper::louds)
        .first()
        .on(&tx)
        .await?
        .unwrap();
    assert!(kept.louds().is_empty());
    let kept = Keeper::filter(Keeper::id.eq(keeper.id))
        .includes(Keeper::louds.unscoped())
        .first()
        .on(&tx)
        .await?
        .unwrap();
    assert_eq!(kept.louds().len(), 1);
    let joined = Keeper::filter(Keeper::id.eq(keeper.id))
        .eager_load(Keeper::louds.unscoped())
        .first()
        .on(&tx)
        .await?
        .unwrap();
    assert_eq!(joined.louds().len(), 1);
    snap(
        "join_unscoped",
        |d| {
            Keeper::query()
                .join_unscoped(Keeper::louds)
                .select(Keeper::id)
                .to_sql(d)
        },
        r#"SELECT "t3_keepers"."id" FROM "t3_keepers" INNER JOIN "t3_beasts" ON "t3_beasts"."keeper_id" = "t3_keepers"."id""#,
        r#"SELECT "t3_keepers"."id" FROM "t3_keepers" INNER JOIN "t3_beasts" ON "t3_beasts"."keeper_id" = "t3_keepers"."id""#,
    );
    tx.rollback().await?;
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    seed(db, ddl).await?;
    guide_sti_associations(db).await?;
    guide_sti_writes(db).await?;
    // Last: a Postgres sequence does not roll back, and the writes above assert their ids.
    unscoped_association(db).await
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("t3_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for statement in ["DROP TABLE t3_beasts", "DROP TABLE t3_keepers"] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
