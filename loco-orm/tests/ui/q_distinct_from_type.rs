include!("support/models.rs");

#[allow(dead_code)]
fn case() {
    let _ = Post::votes.is_distinct_from("ten");
}

fn main() {}
