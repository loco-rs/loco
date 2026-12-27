// An association callback is told `Member<Target>`, new or stored, not a bare row: a draft is
// not a record.
use loco_orm::prelude::*;

fn note(_: &Post, _: &Reader) -> Result<()> {
    Ok(())
}

#[model(table_name = "au_posts")]
#[has_many(readers: Reader, foreign_key = post_id, before_add = note)]
pub struct Post {
    pub id: Id<Post>,
}

#[model(table_name = "au_readers")]
pub struct Reader {
    pub id: Id<Reader>,
    pub post_id: Option<Id<Post>>,
}

fn main() {}
