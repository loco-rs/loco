// A readonly row has no changeset: Rails' `ReadOnlyRecord` on save is a compile error here.
use loco_orm::prelude::*;

#[model(table_name = "rr_widgets")]
pub struct Widget {
    pub id: Id<Widget>,
    pub name: String,
}

async fn write(db: &Db) -> Result<()> {
    let row = Widget::query().readonly().first().on(db).await?.unwrap();
    row.change().set(Widget::name, "x").update(db).await?;
    Ok(())
}

fn main() {}
