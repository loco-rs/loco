// A held child must stand for the relation's target model.
use loco_orm::prelude::*;
use loco_orm::validate::Valid;

#[model(table_name = "vi_posts")]
#[has_many(notes: Reviewed, foreign_key = post_id)]
pub struct Post {
    pub id: Id<Post>,
}

#[model(table_name = "vi_reviews")]
pub struct Reviewed {
    pub id: Id<Reviewed>,
    pub post_id: Option<i64>,
}

struct Stray;

impl Valid for Stray {
    type Model = Post;
    fn check(&self) -> Result<(), loco_orm::error::ValidationErrors> {
        Ok(())
    }
}

fn main() {
    let held = [Stray];
    let _ = Post::notes.holding(&held);
}
