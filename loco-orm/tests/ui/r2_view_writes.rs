// A `#[model(view)]` is not `Writable`: it has no create shape, no setters and
// no bulk writes.
use loco_orm::prelude::*;

#[model(view, table_name = "paperbacks")]
pub struct Paperback {
    pub name: String,
    pub status: i32,
}

async fn write(db: &Db) -> Result<()> {
    let _ = Paperback::new();
    Paperback::query().all_rows().delete_all(db).await?;
    Paperback::filter(Paperback::status.eq(2)).change();
    Ok(())
}

fn main() {
    let _ = write;
}
