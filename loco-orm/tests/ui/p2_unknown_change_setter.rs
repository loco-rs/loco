include!("support/models.rs");

#[allow(dead_code)]
fn case(post: Post) {
    let _ = post.change().set(Post::titel, "x");
}

fn main() {}
// probe-expects: E0599
