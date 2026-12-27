// A `#[model(view)]` is not `Writable`: it has no create shape, no setters and
// no bulk writes.
use loco_orm::prelude::*;

#[model(view, table_name = "paperbacks")]
pub struct Paperback {
    pub name: String,
    pub status: i32,
}

async fn write(db: &Db) -> Result<()> {
    // What `Model::new()` returns. (Calling `new` itself lists every trait with a `new` of the crates in the build.)
    let _: Option<<Paperback as loco_orm::model::Writable>::New> = None;
    Paperback::query().all_rows().delete_all(db).await?;
    Paperback::filter(Paperback::status.eq(2)).change();
    Ok(())
}

fn main() {
    let _ = write;
}
