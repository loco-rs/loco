// `.on(..)` takes a validation context of a model, not a string: contexts are typed.
use loco_orm::prelude::*;

#[model(table_name = "vi_posts")]
#[has_many(notes: Reviewed, foreign_key = post_id)]
pub struct Post {
    pub id: Id<Post>,
    #[validate(presence, on = audit)]
    pub title: Option<String>,
}

#[model(table_name = "vi_reviews")]
pub struct Reviewed {
    pub id: Id<Reviewed>,
    pub post_id: Option<i64>,
}

fn main() {
    let held: [Reviewed; 0] = [];
    let _ = Post::notes.holding(&held).on("audit");
}
