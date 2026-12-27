include!("support/models.rs");

#[allow(dead_code)]
fn case() {
    let _ = Post::votes.in_list(["a", "b"]);
}

fn main() {}
