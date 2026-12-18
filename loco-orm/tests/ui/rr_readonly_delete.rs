// A readonly row cannot be destroyed.
use loco_orm::prelude::*;

#[model(table_name = "rr_widgets")]
pub struct Widget {
    pub id: Id<Widget>,
    pub name: String,
}

async fn write(db: &Db) -> Result<()> {
    let row = Widget::query().readonly().first().on(db).await?.unwrap();
    row.destroy(db).await?;
    Ok(())
}

fn main() {}
