// Public API a user's code relies on, pinned so a change to the generated items shows up here:
// a column type usable as a type and as a value, a belongs_to reader on a nested-loaded record,
// and `get` handing back an owned, sized value inside a callback.
use loco_orm::prelude::*;

#[model]
#[has_many(comments: Comment)]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
    pub slug: Option<String>,
}

#[model]
#[belongs_to(post: Post)]
#[belongs_to(author: Author)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
    pub author_id: Id<Author>,
}

#[model]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

// `post::title` is both the column type and its value.
pub const TITLE: post::title = post::title;

impl Callbacks for Post {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.before_validation(|post| {
            if let (Some(title), None) = (post.get(Post::title), post.get(Post::slug)) {
                post.set(Post::slug, title.to_lowercase());
            }
            Ok(())
        });
    }
}

type Detailed = post::With<(Nested<post::comments, (comment::author,)>,)>;

fn author_names(post: &Detailed) -> Vec<String> {
    post.comments().iter().map(|c| c.author().name.clone()).collect()
}

fn main() {
    let _ = (TITLE, author_names);
}
