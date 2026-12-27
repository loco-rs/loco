// `before_add_in` names an async function that gets the owner, the member and the database.
use loco_orm::prelude::*;
use loco_orm::{Member, Owner};

async fn note(_: Owner<'_, Post>, _: Member<'_, Reader>) -> Result<()> {
    Ok(())
}

#[model(table_name = "au_posts")]
#[has_many(readers: Reader, foreign_key = post_id, before_add_in = note)]
pub struct Post {
    pub id: Id<Post>,
}

#[model(table_name = "au_readers")]
pub struct Reader {
    pub id: Id<Reader>,
    pub post_id: Option<Id<Post>>,
}

fn main() {}
