//! Unit DS (D217): scopes of seven and eight tables (SPEC §3.4), `Grouped::regroup`, an
//! extension trait on `Query<M>` (Rails `extending`) and `create_with` over a default scope.
//! SQL snapshots for SQLite and Postgres; the behaviour runs against SQLite always and Postgres
//! when `ORM_PG_URL` is set. `docs/guide/querying.md` §117 is `guide_page`.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::sql::count_of;
use loco_orm::Dialect;

#[model(table_name = "ds_t1")]
pub struct T1 {
    pub id: Id<T1>,
    pub k: i32,
    pub v: i32,
}

#[model(table_name = "ds_t2")]
pub struct T2 {
    pub id: Id<T2>,
    pub k: i32,
    pub v: i32,
}

#[model(table_name = "ds_t3")]
pub struct T3 {
    pub id: Id<T3>,
    pub k: i32,
    pub v: i32,
}

#[model(table_name = "ds_t4")]
pub struct T4 {
    pub id: Id<T4>,
    pub k: i32,
    pub v: i32,
}

#[model(table_name = "ds_t5")]
pub struct T5 {
    pub id: Id<T5>,
    pub k: i32,
    pub v: i32,
}

#[model(table_name = "ds_t6")]
pub struct T6 {
    pub id: Id<T6>,
    pub k: i32,
    pub v: i32,
}

#[model(table_name = "ds_t7")]
pub struct T7 {
    pub id: Id<T7>,
    pub k: i32,
    pub v: i32,
}

#[model(table_name = "ds_t8")]
pub struct T8 {
    pub id: Id<T8>,
    pub k: i32,
    pub v: i32,
}

/// `belongs_to :bob_firm, -> { where name: "Bob" }`: the link's scope is the new firm's default.
#[model(table_name = "ds_firms")]
pub struct Firm {
    pub id: Id<Firm>,
    pub name: Option<String>,
}

#[model(table_name = "ds_clients")]
#[belongs_to(bob_firm: Firm, foreign_key = firm_id, scope = |q| q.filter(Firm::name.eq("Bob")))]
pub struct Client {
    pub id: Id<Client>,
    pub firm_id: Option<Id<Firm>>,
}

/// A default scope on the first table: `where(v: 5)`.
#[model(table_name = "ds_t1", default_scope = five)]
pub struct Scoped {
    pub id: Id<Scoped>,
    pub k: i32,
    pub v: i32,
}
fn five(q: Query<Scoped>) -> Query<Scoped> {
    q.filter(Scoped::v.eq(5))
}

/// `extending(Module)`: a trait implemented for the query of one model, in scope where the
/// extension is wanted.
pub trait Ranked: Sized {
    /// A query method the module adds: `where(v > 1)`.
    fn above_one(self) -> Self;
    /// A plain method the module adds.
    fn greeting(&self) -> &'static str;
}

impl<L> Ranked for Query<T1, T1, L> {
    fn above_one(self) -> Self {
        self.filter(T1::v.gt(1))
    }
    fn greeting(&self) -> &'static str {
        "hello"
    }
}

const SQLITE_DDL: [&str; 10] = [
    "CREATE TABLE ds_firms (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT)",
    "CREATE TABLE ds_clients (id INTEGER PRIMARY KEY AUTOINCREMENT, firm_id INTEGER)",
    "CREATE TABLE ds_t1 (id INTEGER PRIMARY KEY AUTOINCREMENT, k INTEGER NOT NULL, v INTEGER NOT NULL)",
    "CREATE TABLE ds_t2 (id INTEGER PRIMARY KEY AUTOINCREMENT, k INTEGER NOT NULL, v INTEGER NOT NULL)",
    "CREATE TABLE ds_t3 (id INTEGER PRIMARY KEY AUTOINCREMENT, k INTEGER NOT NULL, v INTEGER NOT NULL)",
    "CREATE TABLE ds_t4 (id INTEGER PRIMARY KEY AUTOINCREMENT, k INTEGER NOT NULL, v INTEGER NOT NULL)",
    "CREATE TABLE ds_t5 (id INTEGER PRIMARY KEY AUTOINCREMENT, k INTEGER NOT NULL, v INTEGER NOT NULL)",
    "CREATE TABLE ds_t6 (id INTEGER PRIMARY KEY AUTOINCREMENT, k INTEGER NOT NULL, v INTEGER NOT NULL)",
    "CREATE TABLE ds_t7 (id INTEGER PRIMARY KEY AUTOINCREMENT, k INTEGER NOT NULL, v INTEGER NOT NULL)",
    "CREATE TABLE ds_t8 (id INTEGER PRIMARY KEY AUTOINCREMENT, k INTEGER NOT NULL, v INTEGER NOT NULL)",
];

const POSTGRES_DDL: [&str; 20] = [
    "DROP TABLE IF EXISTS ds_firms",
    "DROP TABLE IF EXISTS ds_clients",
    "CREATE TABLE ds_firms (id bigserial PRIMARY KEY, name text)",
    "CREATE TABLE ds_clients (id bigserial PRIMARY KEY, firm_id bigint)",
    "DROP TABLE IF EXISTS ds_t1",
    "DROP TABLE IF EXISTS ds_t2",
    "DROP TABLE IF EXISTS ds_t3",
    "DROP TABLE IF EXISTS ds_t4",
    "DROP TABLE IF EXISTS ds_t5",
    "DROP TABLE IF EXISTS ds_t6",
    "DROP TABLE IF EXISTS ds_t7",
    "DROP TABLE IF EXISTS ds_t8",
    "CREATE TABLE ds_t1 (id bigserial PRIMARY KEY, k integer NOT NULL, v integer NOT NULL)",
    "CREATE TABLE ds_t2 (id bigserial PRIMARY KEY, k integer NOT NULL, v integer NOT NULL)",
    "CREATE TABLE ds_t3 (id bigserial PRIMARY KEY, k integer NOT NULL, v integer NOT NULL)",
    "CREATE TABLE ds_t4 (id bigserial PRIMARY KEY, k integer NOT NULL, v integer NOT NULL)",
    "CREATE TABLE ds_t5 (id bigserial PRIMARY KEY, k integer NOT NULL, v integer NOT NULL)",
    "CREATE TABLE ds_t6 (id bigserial PRIMARY KEY, k integer NOT NULL, v integer NOT NULL)",
    "CREATE TABLE ds_t7 (id bigserial PRIMARY KEY, k integer NOT NULL, v integer NOT NULL)",
    "CREATE TABLE ds_t8 (id bigserial PRIMARY KEY, k integer NOT NULL, v integer NOT NULL)",
];

/// `t1 JOIN t2 .. JOIN t8`, each on the previous table's `id`.
type Eight = Query<T1, (T1, T2, T3, T4, T5, T6, T7, T8), ()>;

fn eight() -> Eight {
    T1::query()
        .join_on::<T2, _, _>(T2::k.eq(T1::k))
        .join_on::<T3, _, _>(T3::k.eq(T2::k))
        .join_on::<T4, _, _>(T4::k.eq(T3::k))
        .join_on::<T5, _, _>(T5::k.eq(T4::k))
        .join_on::<T6, _, _>(T6::k.eq(T5::k))
        .join_on::<T7, _, _>(T7::k.eq(T6::k))
        .join_on::<T8, _, _>(T8::k.eq(T7::k))
}

#[test]
fn eight_table_scope_sql() {
    let head = r#"SELECT "ds_t1"."id", "ds_t1"."k", "ds_t1"."v" FROM "ds_t1" "#;
    let joins = r#"INNER JOIN "ds_t2" ON "ds_t2"."k" = "ds_t1"."k" INNER JOIN "ds_t3" ON "ds_t3"."k" = "ds_t2"."k" INNER JOIN "ds_t4" ON "ds_t4"."k" = "ds_t3"."k" INNER JOIN "ds_t5" ON "ds_t5"."k" = "ds_t4"."k" INNER JOIN "ds_t6" ON "ds_t6"."k" = "ds_t5"."k" INNER JOIN "ds_t7" ON "ds_t7"."k" = "ds_t6"."k" INNER JOIN "ds_t8" ON "ds_t8"."k" = "ds_t7"."k""#;
    for (d, tail) in [
        (
            Dialect::Sqlite,
            r#" WHERE "ds_t8"."v" = ? AND "ds_t7"."v" = ?"#,
        ),
        (
            Dialect::Postgres,
            r#" WHERE "ds_t8"."v" = $1 AND "ds_t7"."v" = $2"#,
        ),
    ] {
        let got = eight()
            .filter(T8::v.eq(8))
            .filter(T7::v.eq(7))
            .to_sql(d)
            .unwrap();
        assert_eq!(got, format!("{head}{joins}{tail}"), "{d:?}");
    }
}

#[test]
fn regroup_replaces_the_grouping() {
    let regrouped = T1::query()
        .group(T1::id)
        .regroup(T1::v)
        .select((T1::v, count_of(T1::id)))
        .to_sql(Dialect::Sqlite)
        .unwrap();
    let direct = T1::query()
        .group(T1::v)
        .select((T1::v, count_of(T1::id)))
        .to_sql(Dialect::Sqlite)
        .unwrap();
    assert_eq!(regrouped, direct);
    assert!(
        regrouped.ends_with(r#"GROUP BY "ds_t1"."v""#),
        "{regrouped}"
    );
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    for i in 1..=8 {
        raw::execute(&format!("INSERT INTO ds_t{i} (k, v) VALUES (1, {i})"))
            .run()
            .on(db)
            .await?;
    }
    // Eight tables in one scope: the first row joins the others, read through the eighth and
    // seventh.
    let rows = eight()
        .filter(T8::v.eq(8))
        .filter(T7::v.eq(7))
        .all()
        .on(db)
        .await?;
    assert_eq!(rows.into_iter().map(|t| t.v).collect::<Vec<_>>(), vec![1]);
    // A left join in the eighth place makes its columns optional in a projection.
    let left = T1::query()
        .join_on::<T2, _, _>(T2::k.eq(T1::k))
        .join_on::<T3, _, _>(T3::k.eq(T2::k))
        .join_on::<T4, _, _>(T4::k.eq(T3::k))
        .join_on::<T5, _, _>(T5::k.eq(T4::k))
        .join_on::<T6, _, _>(T6::k.eq(T5::k))
        .join_on::<T7, _, _>(T7::k.eq(T6::k))
        .left_join_on::<T8, _, _>(T8::k.eq(T7::k) & T8::v.eq(99))
        .select((T1::v, T8::v))
        .all()
        .on(db)
        .await?;
    assert_eq!(left, vec![(1, None)]);

    // `regroup`: the last grouping is the grouping.
    let groups = T1::query()
        .group(T1::id)
        .regroup(T1::v)
        .select((T1::v, count_of(T1::id)))
        .all()
        .on(db)
        .await?;
    assert_eq!(groups, vec![(1, 1)]);

    // `extending`: an extension trait is a method on the query.
    let q = T1::query();
    assert_eq!(q.greeting(), "hello");
    assert_eq!(q.above_one().all().on(db).await?.len(), 0);

    // `create_with` under a default scope: the scope's equality is the default of a new row, and
    // an explicit `create_with` value wins over it.
    let made = Scoped::query()
        .create(Scoped::new().set(Scoped::k, 1))
        .on(db)
        .await?;
    assert_eq!(made.v, 5);
    let with = Scoped::query()
        .create_with(Scoped::new().set(Scoped::v, 6))
        .create(Scoped::new().set(Scoped::k, 1))
        .on(db)
        .await?;
    assert_eq!(with.v, 6);
    // A belongs_to build and create start the new row from the link's scope; an explicit value
    // beats that default.
    let client = Client::new().create().on(db).await?;
    let proxy = client.assoc(Client::bob_firm);
    assert_eq!(
        proxy.build(Firm::new()).get(Firm::name),
        Some("Bob".to_owned())
    );
    assert_eq!(
        proxy
            .build(Firm::new().set(Firm::name, "Alice"))
            .get(Firm::name),
        Some("Alice".to_owned())
    );
    let (_, bob) = proxy.create(Firm::new()).on(db).await?;
    assert_eq!(bob.name.as_deref(), Some("Bob"));
    let (_, alice) = proxy
        .create(Firm::new().set(Firm::name, "Alice"))
        .on(db)
        .await?;
    assert_eq!(alice.name.as_deref(), Some("Alice"));
    Ok(())
}

#[tokio::test]
async fn guide_ds_page() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ds_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for i in 1..=8 {
        raw::execute(&format!("DROP TABLE ds_t{i}"))
            .run()
            .on(&db)
            .await?;
    }
    for table in ["ds_firms", "ds_clients"] {
        raw::execute(&format!("DROP TABLE {table}"))
            .run()
            .on(&db)
            .await?;
    }
    Ok(())
}
