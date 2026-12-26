include!("support/models.rs");

#[allow(dead_code)]
fn case(post: Post) {
    let _ = post.comments();
}

fn main() {}
// probe-expects: E0599
