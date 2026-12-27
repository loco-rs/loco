include!("support/models.rs");

use loco_orm::{AggregateInfo, Composed, ComposedWrite, Part};

struct Counted(i32);

impl Composed<Post> for Counted {
    fn matches(&self) -> Cond<Post> {
        Post::votes.eq(self.0)
    }
    fn blank() -> Cond<Post> {
        Post::votes.eq(0)
    }
    fn compose(row: &Post) -> Option<Self> {
        Some(Self(row.votes))
    }
    fn aggregate() -> AggregateInfo {
        AggregateInfo::new::<Post, Self>("counted").map(Post::votes, "n")
    }
}

impl ComposedWrite<Post> for Counted {
    fn decompose(&self) -> Vec<Part<Post>> {
        vec![Part::new(Post::votes, self.0)]
    }
}

fn nil_without_allow_nil(post: Post) {
    // Rails: `NoMethodError` at run time. `Counted` has no `allow_nil: true` (`ComposedNil`).
    let _ = post.change().compose_none::<Counted>();
}

fn main() {}
