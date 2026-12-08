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

fn assigning_a_string(post: Post) {
    // No `converter:` for a string: `Convert<Post, &str>` is not implemented.
    let _ = post.change().compose_from::<Counted, _>("12");
}

fn main() {}
