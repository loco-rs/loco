include!("support/models.rs");

#[allow(dead_code)]
fn case() {
    let _ = Post::query().select(Post::title.as_(Post::votes));
}

fn main() {}
