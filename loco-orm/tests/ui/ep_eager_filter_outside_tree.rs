// EP (D248): a nested `eager_load` puts exactly the tables of its tree in the query's scope, so a
// condition on a table the tree does not read (here `comments`) does not compile.

use loco_orm::prelude::*;

#[model(table_name = "shops")]
#[has_many(items: Item, foreign_key = shop_id)]
pub struct Shop {
    pub id: Id<Shop>,
}

#[model(table_name = "items")]
#[belongs_to(shop: Shop)]
#[has_many(tags: Tag, foreign_key = item_id)]
pub struct Item {
    pub id: Id<Item>,
    pub shop_id: Id<Shop>,
}

#[model(table_name = "tags")]
#[belongs_to(item: Item)]
pub struct Tag {
    pub id: Id<Tag>,
    pub item_id: Id<Item>,
}

#[model(table_name = "notes")]
pub struct Note {
    pub id: Id<Note>,
    pub text: String,
}

async fn probe(db: &Db) -> Result<()> {
    Shop::query()
        .eager_load(Shop::items.eager_load(Item::tags))
        .filter(Note::text.eq("x"))
        .all().on(db)
        .await?;
    Ok(())
}

fn main() {}
