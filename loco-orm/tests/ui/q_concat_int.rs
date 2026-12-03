include!("support/models.rs");

#[allow(dead_code)]
fn case() {
    let _ = concat((Post::title, Post::votes));
}

fn main() {}
