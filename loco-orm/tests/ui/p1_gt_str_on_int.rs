include!("support/models.rs");

#[allow(dead_code)]
fn case() {
    let _ = Post::votes.gt("ten");
}

fn main() {}
