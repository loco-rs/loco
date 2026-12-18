// A write inside `before_destroy_in` does not compile: the hook's executor only reads
// (`E: Executor`, not `Suits<Write>`).
use loco_orm::prelude::*;

#[model(table_name = "aw_captains", callbacks)]
pub struct Captain {
    pub id: Id<Captain>,
    pub name: Option<String>,
}

impl Callbacks for Captain {
    async fn before_destroy_in<E: Executor>(&self, db: &E) -> Result<()> {
        Captain::new().set(Captain::name, "again").create().on(db).await?;
        Ok(())
    }
}

fn main() {}
