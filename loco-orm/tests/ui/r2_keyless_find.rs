// `#[model(primary_key = none)]` is writable in bulk but has no key: an `id` field is a
// plain column, and there is no `find`, `update` or `delete` of one record.
use loco_orm::prelude::*;

#[model(table_name = "events", primary_key = none)]
pub struct Event {
    pub id: i64,
    pub name: String,
}

async fn one(db: &Db) -> Result<()> {
    let event = Event::find(1, db).await?;
    event.destroy(db).await?;
    Ok(())
}

fn main() {
    let _ = one;
}
