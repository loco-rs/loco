use loco_orm::prelude::*;

#[model]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
    pub votes: i32,
}

// D71.1: conditions over one table combine into a condition over that table, so a
// named scope can be typed `-> Cond<Post>`.
fn popular() -> Cond<Post> {
    Post::votes.gt(10) & Post::title.ne("")
}

fn popular_or_new() -> Cond<Post> {
    popular() | Post::id.gt(Id::new(100)) | !Post::votes.lt(0)
}

fn folded(titles: &[&str]) -> Cond<Post> {
    Cond::any_of(titles.iter().map(|t| Post::title.eq(*t))) & Cond::all_of([popular()])
}

fn main() {
    let _ = Post::filter(popular_or_new() & folded(&["a"]));
}
