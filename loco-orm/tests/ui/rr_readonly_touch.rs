// A readonly row cannot be touched, nor touched later.
use loco_orm::prelude::*;

#[model(table_name = "rr_widgets")]
pub struct Widget {
    pub id: Id<Widget>,
    pub name: String,
    pub updated_at: Timestamp,
}

async fn write(db: &Db) -> Result<()> {
    let row = Widget::query().readonly().first().on(db).await?.unwrap();
    row.touch(db).await?;
    row.touch_later(db).await?;
    Ok(())
}

fn main() {}
