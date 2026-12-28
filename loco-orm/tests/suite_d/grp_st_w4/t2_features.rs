//! Single-table inheritance: a subtype is a model over the base table with a
//! `type IN (..)` condition that survives `unscoped()`; creating one writes its discriminator;
//! `becomes` reads a row as a sibling; a closed `#[sti_enum]` family answers what a base row
//! is, and an unknown discriminator is `Error::Decode`. SQL snapshots for SQLite and
//! Postgres; the behaviour runs against SQLite always and Postgres when `ORM_PG_URL` is set.
//! `docs/guide/querying.md` §53 is `guide_sti`.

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

/// The class names stored in `t2_animals.kind` (`inheritance_column`).
#[db_enum]
pub enum Kind {
    #[stored("Dog")]
    Dog,
    #[stored("Puppy")]
    Puppy,
    #[stored("Cat")]
    Cat,
}

#[model(table_name = "t2_animals", sti(column = kind))]
pub struct Animal {
    pub id: Id<Animal>,
    pub kind: Option<Kind>,
    pub name: String,
    // The base holds every column a subtype reads: the family builds a subtype from it.
    pub owner_id: Option<Id<Owner>>,
}

#[model(table_name = "t2_animals", sti(column = kind, kinds = [Kind::Dog, Kind::Puppy]))]
#[belongs_to(owner: Owner)]
pub struct Dog {
    pub id: Id<Dog>,
    pub kind: Kind,
    pub name: String,
    pub owner_id: Option<Id<Owner>>,
}

#[model(table_name = "t2_animals", sti(column = kind, kinds = [Kind::Puppy]))]
pub struct Puppy {
    pub id: Id<Puppy>,
    pub kind: Kind,
    pub name: String,
    pub owner_id: Option<Id<Owner>>,
}

#[model(table_name = "t2_animals", sti(column = kind, kinds = [Kind::Cat]))]
pub struct Cat {
    pub id: Id<Cat>,
    pub kind: Kind,
    pub name: String,
    pub owner_id: Option<Id<Owner>>,
}

#[model(table_name = "t2_owners")]
#[has_many(dogs: Dog)]
pub struct Owner {
    pub id: Id<Owner>,
    pub name: String,
}

#[sti_enum(base = Animal, kind = Kind, column = kind)]
#[allow(dead_code)] // the test matches on the variant, not its payload
pub enum AnyAnimal {
    #[base]
    Animal(Animal),
    Dog(Dog),
    Puppy(Puppy),
    Cat(Cat),
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE t2_owners (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE t2_animals (id INTEGER PRIMARY KEY AUTOINCREMENT, kind TEXT, \
     name TEXT NOT NULL, owner_id INTEGER)",
];

const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS t2_animals",
    "DROP TABLE IF EXISTS t2_owners",
    "CREATE TABLE t2_owners (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE t2_animals (id bigserial PRIMARY KEY, kind text, name text NOT NULL, \
     owner_id bigint)",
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

const COLUMNS: &str =
    r#""t2_animals"."id", "t2_animals"."kind", "t2_animals"."name", "t2_animals"."owner_id""#;

#[test]
fn a_subtype_selects_its_kinds() {
    // Rails: `Dog.all` is `WHERE "animals"."kind" IN ('Dog', 'Puppy')`, `Cat.all` is `= 'Cat'`.
    snap(
        "dog",
        |d| Dog::query().select(Dog::id).to_sql(d),
        r#"SELECT "t2_animals"."id" FROM "t2_animals" WHERE "t2_animals"."kind" IN (?, ?)"#,
        r#"SELECT "t2_animals"."id" FROM "t2_animals" WHERE "t2_animals"."kind" IN ($1, $2)"#,
    );
    snap(
        "cat",
        |d| Cat::query().select(Cat::id).to_sql(d),
        r#"SELECT "t2_animals"."id" FROM "t2_animals" WHERE "t2_animals"."kind" = ?"#,
        r#"SELECT "t2_animals"."id" FROM "t2_animals" WHERE "t2_animals"."kind" = $1"#,
    );
    snap(
        "base",
        |d| Animal::query().select(Animal::id).to_sql(d),
        r#"SELECT "t2_animals"."id" FROM "t2_animals""#,
        r#"SELECT "t2_animals"."id" FROM "t2_animals""#,
    );
    let _ = COLUMNS;
}

#[test]
fn unscoped_keeps_the_type_condition() {
    // Rails: `Cat.unscoped` still has the type condition; only the default scope goes.
    snap(
        "unscoped",
        |d| Cat::unscoped().select(Cat::id).to_sql(d),
        r#"SELECT "t2_animals"."id" FROM "t2_animals" WHERE "t2_animals"."kind" = ?"#,
        r#"SELECT "t2_animals"."id" FROM "t2_animals" WHERE "t2_animals"."kind" = $1"#,
    );
}

async fn seed(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    Ok(())
}

/// `Dog.create`, `Cat.create`, `Animal.create`: the subtype writes its own `kind`.
async fn guide_sti(db: &Db) -> Result<()> {
    let rex = Dog::new().set(Dog::name, "Rex").create().on(db).await?;
    let bit = Puppy::new().set(Puppy::name, "Bit").create().on(db).await?;
    let tom = Cat::new().set(Cat::name, "Tom").create().on(db).await?;
    let thing = Animal::new()
        .set(Animal::name, "Thing")
        .create()
        .on(db)
        .await?;
    assert_eq!(rex.kind, Kind::Dog);
    assert_eq!(bit.kind, Kind::Puppy);
    assert_eq!(tom.kind, Kind::Cat);
    assert_eq!(thing.kind, None);

    // A subtype counts its descendants; the base counts everything.
    assert_eq!(Animal::query().count().on(db).await?, 4);
    assert_eq!(Dog::query().count().on(db).await?, 2);
    assert_eq!(Puppy::query().count().on(db).await?, 1);
    assert_eq!(Cat::query().count().on(db).await?, 1);
    // `Cat.find(dog_id)` is `RecordNotFound`.
    assert!(matches!(
        Cat::find(Id::new(rex.id.into_inner())).on(db).await,
        Err(Error::NotFound { .. })
    ));

    // The family answers what each base row is.
    let all = AnyAnimal::all(Animal::query().order(Animal::id.asc()))
        .on(db)
        .await?;
    let kinds: Vec<Option<Kind>> = all.iter().map(AnyAnimal::kind).collect();
    assert_eq!(
        kinds,
        vec![Some(Kind::Dog), Some(Kind::Puppy), Some(Kind::Cat), None]
    );
    assert!(matches!(&all[1], AnyAnimal::Puppy(p) if p.name == "Bit"));
    assert!(matches!(
        AnyAnimal::find(Id::<Animal>::new(tom.id.into_inner()))
            .on(db)
            .await?,
        AnyAnimal::Cat(_)
    ));

    // `becomes` keeps the attributes (the discriminator too); `becomes_as` writes the
    // target's own, and into the base clears it.
    let as_cat: Cat = rex.becomes()?;
    assert_eq!((as_cat.name.as_str(), as_cat.kind), ("Rex", Kind::Dog));
    let really_cat: Cat = rex.becomes_as()?;
    assert_eq!(really_cat.kind, Kind::Cat);
    let plain: Animal = really_cat.becomes_as()?;
    assert_eq!(plain.kind, None);

    // `update_all` and `delete_all` reach only the subtype's rows.
    let renamed = Cat::query()
        .change()
        .set(Cat::name, "Felix")
        .update_all()
        .on(db)
        .await?;
    assert_eq!(renamed, 1);
    assert_eq!(Dog::query().delete_all().on(db).await?, 2);
    assert_eq!(Animal::query().count().on(db).await?, 2);
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    seed(db, ddl).await?;
    guide_sti(db).await?;

    // An association to a subtype is read through its condition.
    let ann = Owner::new().set(Owner::name, "Ann").create().on(db).await?;
    let rex = Dog::new()
        .set(Dog::name, "Rex")
        .set(Dog::owner_id, ann.id)
        .create()
        .on(db)
        .await?;
    Cat::new().set(Cat::name, "Tom").create().on(db).await?;
    let dogs = ann.related(Owner::dogs).all().on(db).await?;
    assert_eq!(dogs.len(), 1);
    assert_eq!(dogs[0].id, rex.id);
    let owner = rex.related(Dog::owner).sole().on(db).await?;
    assert_eq!(owner.id, ann.id);
    // A graph writes the type of its root and of what it holds.
    let bo = Graph::create(Owner::new().set(Owner::name, "Bo"))
        .has_many(Owner::dogs, Dog::new().set(Dog::name, "Gus"))
        .save()
        .on(db)
        .await?;
    let gus = bo.related(Owner::dogs).sole().on(db).await?;
    assert_eq!(gus.kind, Kind::Dog);
    let dot = Graph::create(Dog::new().set(Dog::name, "Dot"));
    let dot = dot.save().on(db).await?;
    assert_eq!(dot.kind, Kind::Dog);
    for made in [gus.id, dot.id] {
        Dog::find(made).on(db).await?.destroy().on(db).await?;
    }

    // A discriminator outside the closed set is `Error::Decode`, never a panic.
    raw::execute("INSERT INTO t2_animals (kind, name) VALUES ('Dragon', 'Smaug')")
        .run()
        .on(db)
        .await?;
    assert!(matches!(
        AnyAnimal::all(Animal::query()).on(db).await,
        Err(Error::Decode { .. })
    ));
    // The subtypes never select it.
    assert_eq!(Dog::query().count().on(db).await?, 1);
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("t2_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for statement in ["DROP TABLE t2_animals", "DROP TABLE t2_owners"] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
