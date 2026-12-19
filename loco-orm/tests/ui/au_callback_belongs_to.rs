// `before_add` is a collection's callback: a `belongs_to` has nothing to add to.
use loco_orm::prelude::*;
use loco_orm::Member;

fn note(_: &Reader, _: Member<'_, Post>) -> Result<()> {
    Ok(())
}

#[model(table_name = "au_posts")]
pub struct Post {
    pub id: Id<Post>,
}

#[model(table_name = "au_readers")]
#[belongs_to(post: Post, foreign_key = post_id, before_add = note)]
pub struct Reader {
    pub id: Id<Reader>,
    pub post_id: Option<Id<Post>>,
}

fn main() {}
