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
use loco_orm::{raw, ConnectOptions, FixedClock};

async fn connect(url: &str) -> Result<Db> {
    let at = "2026-01-01T00:00:00Z".parse().unwrap();
    Db::connect_with(ConnectOptions::new(url).clock(FixedClock(at))).await
}

#[model(table_name = "e3_owners")]
pub struct Owner {
    pub id: Id<Owner>,
    pub name: String,
}

#[model(table_name = "e3_parts")]
#[belongs_to(owner: Owner)]
pub struct Part {
    pub id: Id<Part>,
    pub owner_id: Id<Owner>,
}

/// `belongs_to :owner, dependent: :destroy`.
#[model(table_name = "e3_parts")]
#[belongs_to(owner: Owner, dependent = delete)]
pub struct DestroyingPart {
    pub id: Id<DestroyingPart>,
    pub owner_id: Id<Owner>,
}

/// `belongs_to :owner, dependent: :delete`.
#[model(table_name = "e3_parts")]
#[belongs_to(owner: Owner, dependent = delete_all)]
pub struct DeletingPart {
    pub id: Id<DeletingPart>,
    pub owner_id: Id<Owner>,
}

/// `Category`: linked by its `name`, not its id.
#[model(table_name = "e3_categories")]
#[has_many(items: Item, foreign_key = category_name, primary_key = name)]
pub struct Category {
    pub id: Id<Category>,
    pub name: String,
    #[column(default)]
    pub items_count: i32,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
}

/// `belongs_to :category, primary_key: :name, foreign_key: :category_name, counter_cache, touch`.
#[model(table_name = "e3_items")]
#[belongs_to(category: Category, foreign_key = category_name, primary_key = name, counter_cache = items_count, touch)]
pub struct Item {
    pub id: Id<Item>,
    pub category_name: Option<String>,
    pub label: Option<String>,
}

/// `Club`: `has_one :member, touch: true`.
#[model(table_name = "e3_clubs")]
#[has_one(member: Member, foreign_key = club_id, touch)]
pub struct Club {
    pub id: Id<Club>,
    pub name: Option<String>,
}

#[model(table_name = "e3_members")]
pub struct Member {
    pub id: Id<Member>,
    pub club_id: Option<i64>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
}

const SQLITE_DDL: [&str; 6] = [
    "CREATE TABLE e3_categories (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, items_count INTEGER NOT NULL DEFAULT 0, updated_at TEXT)",
    "CREATE TABLE e3_items (id INTEGER PRIMARY KEY AUTOINCREMENT, category_name TEXT, label TEXT)",
    "CREATE TABLE e3_clubs (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT)",
    "CREATE TABLE e3_members (id INTEGER PRIMARY KEY AUTOINCREMENT, club_id INTEGER, updated_at TEXT)",
    "CREATE TABLE e3_owners (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE e3_parts (id INTEGER PRIMARY KEY AUTOINCREMENT, owner_id INTEGER NOT NULL)",
];

const POSTGRES_DDL: [&str; 12] = [
    "DROP TABLE IF EXISTS e3_items",
    "DROP TABLE IF EXISTS e3_categories",
    "DROP TABLE IF EXISTS e3_members",
    "DROP TABLE IF EXISTS e3_clubs",
    "CREATE TABLE e3_categories (id bigserial PRIMARY KEY, name text NOT NULL, items_count integer NOT NULL DEFAULT 0, updated_at timestamp)",
    "CREATE TABLE e3_items (id bigserial PRIMARY KEY, category_name text, label text)",
    "CREATE TABLE e3_clubs (id bigserial PRIMARY KEY, name text)",
    "CREATE TABLE e3_members (id bigserial PRIMARY KEY, club_id bigint, updated_at timestamp)",
    "DROP TABLE IF EXISTS e3_parts",
    "DROP TABLE IF EXISTS e3_owners",
    "CREATE TABLE e3_owners (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE e3_parts (id bigserial PRIMARY KEY, owner_id bigint NOT NULL)",
];

/// `part.destroy` takes its owner with it; `part.delete`-style `delete_all` does too, in one
/// statement; a plain `belongs_to` leaves the owner alone.
async fn guide_dependent_page(db: &Db) -> Result<()> {
    let make = |name: &'static str| async move {
        let owner = Owner::new().set(Owner::name, name).create().on(db).await?;
        let part = Part::new()
            .set(Part::owner_id, owner.id)
            .create()
            .on(db)
            .await?;
        Ok::<_, Error>((owner, part))
    };
    let (_, plain) = make("plain").await?;
    plain.destroy().on(db).await?;
    assert_eq!(Owner::query().count().on(db).await?, 1);

    let (_, part) = make("destroyed").await?;
    DestroyingPart::find(Id::new(*part.id.get()))
        .on(db)
        .await?
        .destroy()
        .on(db)
        .await?;
    assert_eq!(Owner::query().count().on(db).await?, 1);

    let (_, part) = make("deleted").await?;
    DeletingPart::find(Id::new(*part.id.get()))
        .on(db)
        .await?
        .destroy()
        .on(db)
        .await?;
    assert_eq!(Owner::query().count().on(db).await?, 1);
    Ok(())
}

/// `belongs_to :category, primary_key: :name`: the link compares `categories.name`, a preload,
/// a join, `where(category: record)`, the writers and the counter cache all follow it.
async fn guide_primary_key_page(db: &Db) -> Result<()> {
    let books = Category::new()
        .set(Category::name, "books")
        .create()
        .on(db)
        .await?;
    let music = Category::new()
        .set(Category::name, "music")
        .create()
        .on(db)
        .await?;
    let item = Item::new()
        .set(Item::category_name, "books")
        .create()
        .on(db)
        .await?;
    assert_eq!(Category::find(books.id).on(db).await?.items_count, 1);

    let found = Item::query()
        .includes(Item::category)
        .first()
        .on(db)
        .await?
        .unwrap();
    assert_eq!(found.category().unwrap().id, books.id);
    let owned = Category::query()
        .includes(Category::items)
        .filter(Category::id.eq(books.id))
        .first()
        .on(db)
        .await?
        .unwrap();
    assert_eq!(owned.items().len(), 1);

    let moved = item.assoc(Item::category).set(&music).on(db).await?;
    assert_eq!(moved.category_name.as_deref(), Some("music"));
    assert_eq!(Category::find(books.id).on(db).await?.items_count, 0);
    assert_eq!(Category::find(music.id).on(db).await?.items_count, 1);
    assert_eq!(
        Item::query()
            .filter(Item::category.is(&music)?)
            .count()
            .on(db)
            .await?,
        1
    );
    assert_eq!(
        Item::query()
            .joins(Item::category)
            .filter(Category::name.eq("music"))
            .count()
            .on(db)
            .await?,
        1
    );
    Ok(())
}

fn stamp(text: &str) -> NaiveDateTime {
    text.parse().unwrap()
}

/// A `has_one(touch)` touches the owned row at the end of the save (Rails `touch_later`), so a
/// child the same graph save inserts is touched too: `INSERT` owner, `INSERT` child, `UPDATE` child.
async fn touch_reaches_the_child_inserted_by_the_same_save(db: &Db) -> Result<()> {
    let saved = loco_orm::Graph::create(Club::new().set(Club::name, "oaks"))
        .has_one(Club::member, Member::new())
        .save()
        .on(db)
        .await?;
    let member = Member::query()
        .order(Member::id)
        .all()
        .on(db)
        .await?
        .pop()
        .unwrap();
    assert_eq!(member.club_id, Some(*saved.id.get()));
    assert_eq!(member.updated_at, Some(stamp("2026-01-01T00:00:00")));
    Ok(())
}

/// `touch` moves `updated_at` on the touched row only, to the clock's time: an owner's update
/// touches its `has_one` row, an item's update touches the category its `name` links to (not the
/// category whose id equals that name), and `Model::touch` of the owner does the same.
async fn guide_touch_page(db: &Db) -> Result<()> {
    let old = "2000-01-01 00:00:00";
    let clubs = [
        Club::new().set(Club::name, "a").create().on(db).await?,
        Club::new().set(Club::name, "b").create().on(db).await?,
    ];
    for club in &clubs {
        Member::new()
            .set(Member::club_id, *club.id.get())
            .create()
            .on(db)
            .await?;
    }
    raw::execute(&format!("UPDATE e3_members SET updated_at = '{old}'"))
        .run()
        .on(db)
        .await?;
    let now = stamp("2026-01-01T00:00:00");

    clubs[0]
        .clone()
        .change()
        .set(Club::name, "renamed")
        .update()
        .on(db)
        .await?;
    let after: Vec<_> = Member::query()
        .order(Member::id)
        .all()
        .on(db)
        .await?
        .iter()
        .map(|m| m.updated_at)
        .collect();
    assert_eq!(after, vec![Some(now), Some(stamp("2000-01-01T00:00:00"))]);

    raw::execute(&format!("UPDATE e3_members SET updated_at = '{old}'"))
        .run()
        .on(db)
        .await?;
    clubs[1].touch().on(db).await?;
    let after: Vec<_> = Member::query()
        .order(Member::id)
        .all()
        .on(db)
        .await?
        .iter()
        .map(|m| m.updated_at)
        .collect();
    assert_eq!(after, vec![Some(stamp("2000-01-01T00:00:00")), Some(now)]);

    // The item links by name `"2"`; the category whose *id* is 2 is the wrong row.
    let by_id = Category::new()
        .set(Category::name, "by-id")
        .create()
        .on(db)
        .await?;
    let by_id_two = if *by_id.id.get() == 2 {
        by_id
    } else {
        Category::find(Id::new(2)).on(db).await?
    };
    let named = Category::new()
        .set(Category::name, "2")
        .create()
        .on(db)
        .await?;
    raw::execute(&format!("UPDATE e3_categories SET updated_at = '{old}'"))
        .run()
        .on(db)
        .await?;
    let item = Item::new()
        .set(Item::category_name, "2")
        .create()
        .on(db)
        .await?;
    raw::execute(&format!("UPDATE e3_categories SET updated_at = '{old}'"))
        .run()
        .on(db)
        .await?;
    item.change().set(Item::label, "x").update().on(db).await?;
    let stamps: Vec<_> = Category::query()
        .filter(Category::id.in_list([by_id_two.id, named.id]))
        .order(Category::id)
        .all()
        .on(db)
        .await?
        .iter()
        .map(|c| (c.name.clone(), c.updated_at))
        .collect();
    assert_eq!(
        stamps,
        vec![
            (by_id_two.name.clone(), Some(stamp("2000-01-01T00:00:00"))),
            ("2".to_owned(), Some(now)),
        ]
    );
    Ok(())
}

/// More keys than `BIND_CHUNK`: every parent still gets its target.
async fn chunked_preload(db: &Db, many: &str) -> Result<()> {
    raw::execute(many).run().on(db).await?;
    raw::execute("INSERT INTO e3_parts (owner_id) SELECT id FROM e3_owners WHERE name = 'many'")
        .run()
        .on(db)
        .await?;
    let parts = Part::query().includes(Part::owner).all().on(db).await?;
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
            .joins(Item::category)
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
    let db = connect("sqlite::memory:").await?;
    for statement in SQLITE_DDL {
        raw::execute(statement).run().on(&db).await?;
    }
    guide_dependent_page(&db).await?;
    guide_primary_key_page(&db).await?;
    guide_touch_page(&db).await?;
    touch_reaches_the_child_inserted_by_the_same_save(&db).await?;
    chunked_preload(
        &db,
        "WITH RECURSIVE c(n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM c WHERE n < 10050) \
         INSERT INTO e3_owners (name) SELECT 'many' FROM c",
    )
    .await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_test_url() else {
        eprintln!("e3_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = connect(&url).await?;
    for statement in POSTGRES_DDL {
        raw::execute(statement).run().on(&db).await?;
    }
    guide_dependent_page(&db).await?;
    touch_reaches_the_child_inserted_by_the_same_save(&db).await?;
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
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
