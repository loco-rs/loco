//! Fixture associations (D651): composite-key label references, inline habtm with a given
//! owner id and timestamped join rows, STI `type` columns. (A relation named like its own column is refused by `#[model]` at compile
//! time, so Rails' "ignores `belongs_to` symbols if association and foreign key are named the
//! same" has no Loco case.)
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::fixtures::{composite_identify, identify, Fixtures};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table_name = "fxa_orders", primary_key = (shop_id, id))]
pub struct Order {
    pub shop_id: i64,
    #[column(default)]
    pub id: i64,
    pub title: String,
}

#[model(table_name = "fxa_items")]
#[belongs_to(order: Order, foreign_key = (shop_id, order_id))]
pub struct Item {
    pub id: Id<Item>,
    pub shop_id: Option<i64>,
    pub order_id: Option<i64>,
    pub name: String,
}

#[model(table_name = "fxa_posts")]
#[has_and_belongs_to_many(tags: Tag, join_table = "fxa_posts_tags")]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
}

#[model(table_name = "fxa_tags")]
pub struct Tag {
    pub id: Id<Tag>,
    pub name: String,
}

/// STI: the `type` column is an ordinary value.
#[model(table_name = "fxa_vehicles")]
pub struct Vehicle {
    pub id: Id<Vehicle>,
    pub r#type: String,
    pub name: String,
}

async fn every_check(db: &Db, dialect: Dialect) -> Result<()> {
    let (pk, int) = match dialect {
        Dialect::Sqlite => ("INTEGER PRIMARY KEY", "INTEGER"),
        _ => ("bigint PRIMARY KEY", "bigint"),
    };
    for t in [
        "fxa_posts_tags",
        "fxa_posts",
        "fxa_tags",
        "fxa_items",
        "fxa_orders",
        "fxa_vehicles",
    ] {
        raw::execute(&format!("DROP TABLE IF EXISTS {t}"))
            .run()
            .on(db)
            .await?;
    }
    let ddl = [
        format!("CREATE TABLE fxa_orders (shop_id {int} NOT NULL, id {int} NOT NULL, title text NOT NULL, PRIMARY KEY (shop_id, id))"),
        format!("CREATE TABLE fxa_items (id {pk}, shop_id {int}, order_id {int}, name text NOT NULL)"),
        format!("CREATE TABLE fxa_posts (id {pk}, title text NOT NULL)"),
        format!("CREATE TABLE fxa_tags (id {pk}, name text NOT NULL)"),
        format!("CREATE TABLE fxa_posts_tags (post_id {int} NOT NULL, tag_id {int} NOT NULL, created_at TIMESTAMP NOT NULL, updated_at TIMESTAMP NOT NULL)"),
        format!("CREATE TABLE fxa_vehicles (id {pk}, type text NOT NULL, name text NOT NULL)"),
    ];
    for sql in ddl {
        raw::execute(&sql).run().on(db).await?;
    }

    // Composite key: a label reference fills every key column with composite_identify.
    let fx = Fixtures::new()
        .table::<Order>("cpk_order:\n  title: First\n")?
        .table::<Item>("pen:\n  order: cpk_order\n  name: Pen\n")?
        .refer(Item::order);
    let tx = db.begin().await?;
    fx.load().on(&tx).await?;
    let want = composite_identify("cpk_order", 2);
    let order = Order::query().all().on(&tx).await?.pop().unwrap();
    assert_eq!(
        (order.shop_id, order.id),
        (want[0], want[1]),
        "the composite key"
    );
    let item = Item::query().all().on(&tx).await?.pop().unwrap();
    assert_eq!(
        (item.shop_id, item.order_id),
        (Some(want[0]), Some(want[1]))
    );
    drop(tx);

    // Inline habtm: the owner's given id is used for its join rows, and a join table with
    // timestamp columns gets them filled.
    let at = "2023-11-14T22:13:20Z".parse::<Timestamp>().unwrap();
    let fx = Fixtures::new()
        .at(at)
        .table::<Post>("welcome:\n  id: 4242\n  title: Hi\n  tags: [rust, orm]\nplain:\n  title: P\n  tags: [rust]\n")?
        .table::<Tag>("rust:\n  name: Rust\norm:\n  name: Orm\n")?
        .habtm(Post::tags);
    let tx = db.begin().await?;
    assert_eq!(fx.load().on(&tx).await?, 2 + 2 + 3);
    let welcome = Post::find(Id::new(4242)).on(&tx).await?;
    assert_eq!(welcome.related(Post::tags).all().on(&tx).await?.len(), 2);
    let plain: Post = fx.get("plain").on(&tx).await?;
    assert_eq!(plain.related(Post::tags).all().on(&tx).await?.len(), 1);
    assert_eq!(plain.id.into_inner(), identify("plain"));
    drop(tx);

    // STI's `type` is an ordinary value.
    let fx = Fixtures::new().table::<Vehicle>(
        "car:\n  type: Car\n  name: Beetle\ntruck:\n  type: Truck\n  name: Mack\n",
    )?;
    let tx = db.begin().await?;
    fx.load().on(&tx).await?;
    let kinds: Vec<String> = Vehicle::query()
        .all()
        .on(&tx)
        .await?
        .into_iter()
        .map(|v| v.r#type)
        .collect();
    assert_eq!(kinds.len(), 2);
    assert!(kinds.contains(&"Car".to_string()) && kinds.contains(&"Truck".to_string()));
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, Dialect::Sqlite).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, Dialect::Postgres).await
}
