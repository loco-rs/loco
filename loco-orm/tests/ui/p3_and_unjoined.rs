include!("support/models.rs");

#[allow(dead_code)]
fn case() {
    let _ = Post::query().filter(Post::votes.gt(1) & User::email.eq("a"));
}

fn main() {}
