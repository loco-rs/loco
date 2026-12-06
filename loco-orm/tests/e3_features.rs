//! Unit E3 (D170): a `belongs_to` with `dependent` (the target goes after the owner's own
//! `DELETE`), and a preload over more keys than one statement binds (chunked). Behaviour runs
//! on SQLite always and on Postgres when `ORM_PG_URL` is set. `docs/guide/querying.md`
//! §74 is `guide_dependent_page`.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table = "e3_owners")]
pub struct Owner {
    pub id: Id<Owner>,
    pub name: String,
}

#[model(table = "e3_parts")]
#[belongs_to(owner: Owner)]
pub struct Part {
    pub id: Id<Part>,
    pub owner_id: Id<Owner>,
}

/// `belongs_to :owner, dependent: :destroy`.
#[model(table = "e3_parts")]
#[belongs_to(owner: Owner, dependent = delete)]
pub struct DestroyingPart {
    pub id: Id<DestroyingPart>,
    pub owner_id: Id<Owner>,
}

/// `belongs_to :owner, dependent: :delete`.
#[model(table = "e3_parts")]
#[belongs_to(owner: Owner, dependent = delete_all)]
pub struct DeletingPart {
    pub id: Id<DeletingPart>,
    pub owner_id: Id<Owner>,
}

/// `Category`: linked by its `name`, not its id.
#[model(table = "e3_categories")]
#[has_many(items: Item, foreign_key = category_name, primary_key = name)]
pub struct Category {
    pub id: Id<Category>,
    pub name: String,
    #[column(default)]
    pub items_count: i32,
}

/// `belongs_to :category, primary_key: :name, foreign_key: :category_name, counter_cache`.
#[model(table = "e3_items")]
#[belongs_to(category: Category, foreign_key = category_name, primary_key = name, counter_cache = items_count)]
pub struct Item {
    pub id: Id<Item>,
    pub category_name: Option<String>,
}

const SQLITE_DDL: [&str; 4] = [
    "CREATE TABLE e3_categories (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, items_count INTEGER NOT NULL DEFAULT 0)",
    "CREATE TABLE e3_items (id INTEGER PRIMARY KEY AUTOINCREMENT, category_name TEXT)",
    "CREATE TABLE e3_owners (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE e3_parts (id INTEGER PRIMARY KEY AUTOINCREMENT, owner_id INTEGER NOT NULL)",
];

const POSTGRES_DDL: [&str; 8] = [
    "DROP TABLE IF EXISTS e3_items",
    "DROP TABLE IF EXISTS e3_categories",
    "CREATE TABLE e3_categories (id bigserial PRIMARY KEY, name text NOT NULL, items_count integer NOT NULL DEFAULT 0)",
    "CREATE TABLE e3_items (id bigserial PRIMARY KEY, category_name text)",
    "DROP TABLE IF EXISTS e3_parts",
    "DROP TABLE IF EXISTS e3_owners",
    "CREATE TABLE e3_owners (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE e3_parts (id bigserial PRIMARY KEY, owner_id bigint NOT NULL)",
];

/// `part.destroy` takes its owner with it; `part.delete`-style `delete_all` does too, in one
/// statement; a plain `belongs_to` leaves the owner alone.
async fn guide_dependent_page(db: &Db) -> Result<()> {
    let make = |name: &'static str| async move {
        let owner = Owner::new().name(name).create(db).await?;
        let part = Part::new().owner_id(owner.id).create(db).await?;
        Ok::<_, Error>((owner, part))
    };
    let (_, plain) = make("plain").await?;
    plain.delete(db).await?;
    assert_eq!(Owner::query().count(db).await?, 1);

    let (_, part) = make("destroyed").await?;
    DestroyingPart::find(Id::new(*part.id.get()), db)
        .await?
        .delete(db)
        .await?;
    assert_eq!(Owner::query().count(db).await?, 1);

    let (_, part) = make("deleted").await?;
    DeletingPart::find(Id::new(*part.id.get()), db)
        .await?
        .delete(db)
        .await?;
    assert_eq!(Owner::query().count(db).await?, 1);
    Ok(())
}

/// `belongs_to :category, primary_key: :name`: the link compares `categories.name`, a preload,
/// a join, `where(category: record)`, the writers and the counter cache all follow it.
async fn guide_primary_key_page(db: &Db) -> Result<()> {
    let books = Category::new().name("books").create(db).await?;
    let music = Category::new().name("music").create(db).await?;
    let item = Item::new().category_name("books").create(db).await?;
    assert_eq!(Category::find(books.id, db).await?.items_count, 1);

    let found = Item::query().with(Item::category).first(db).await?.unwrap();
    assert_eq!(found.category().unwrap().id, books.id);
    let owned = Category::query()
        .with(Category::items)
        .filter(Category::id.eq(books.id))
        .first(db)
        .await?
        .unwrap();
    assert_eq!(owned.items().len(), 1);

    let moved = item.assoc(Item::category).set(&music, db).await?;
    assert_eq!(moved.category_name.as_deref(), Some("music"));
    assert_eq!(Category::find(books.id, db).await?.items_count, 0);
    assert_eq!(Category::find(music.id, db).await?.items_count, 1);
    assert_eq!(
        Item::query()
            .filter(Item::category.is(&music))
            .count(db)
            .await?,
        1
    );
    assert_eq!(
        Item::query()
            .join(Item::category)
            .filter(Category::name.eq("music"))
            .count(db)
            .await?,
        1
    );
    Ok(())
}

/// More keys than `BIND_CHUNK`: every parent still gets its target.
async fn chunked_preload(db: &Db, many: &str) -> Result<()> {
    raw::execute(many).run(db).await?;
    raw::execute("INSERT INTO e3_parts (owner_id) SELECT id FROM e3_owners WHERE name = 'many'")
        .run(db)
        .await?;
    let parts = Part::query().with(Part::owner).all(db).await?;
    let many_rows = parts.iter().filter(|p| p.owner().name == "many").count();
    assert_eq!(many_rows, 10_050);
    Ok(())
}

/// The statement for `Item.joins(:category)`: the join compares the named column.
#[test]
fn primary_key_join_sql() {
    for (dialect, quote) in [
        (loco_orm::Dialect::Sqlite, '"'),
        (loco_orm::Dialect::Postgres, '"'),
    ] {
        let sql = Item::query()
            .join(Item::category)
            .select(Item::id)
            .to_sql(dialect)
            .unwrap();
        let q = quote;
        assert_eq!(
            sql,
            format!(
                "SELECT {q}e3_items{q}.{q}id{q} FROM {q}e3_items{q} INNER JOIN {q}e3_categories{q} ON {q}e3_categories{q}.{q}name{q} = {q}e3_items{q}.{q}category_name{q}"
            )
        );
    }
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    for statement in SQLITE_DDL {
        raw::execute(statement).run(&db).await?;
    }
    guide_dependent_page(&db).await?;
    guide_primary_key_page(&db).await?;
    chunked_preload(
        &db,
        "WITH RECURSIVE c(n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM c WHERE n < 10050) \
         INSERT INTO e3_owners (name) SELECT 'many' FROM c",
    )
    .await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        eprintln!("e3_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    for statement in POSTGRES_DDL {
        raw::execute(statement).run(&db).await?;
    }
    guide_dependent_page(&db).await?;
    chunked_preload(
        &db,
        "INSERT INTO e3_owners (name) SELECT 'many' FROM generate_series(1, 10050)",
    )
    .await?;
    for statement in [
        "DROP TABLE e3_parts",
        "DROP TABLE e3_owners",
        "DROP TABLE e3_items",
        "DROP TABLE e3_categories",
    ] {
        raw::execute(statement).run(&db).await?;
    }
    Ok(())
}
