include!("support/models.rs");

#[allow(dead_code)]
fn case() {
    let _ = Post::title.overlaps(["a"]);
}

fn main() {}
