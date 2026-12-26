include!("support/models.rs");

#[allow(dead_code)]
fn case() {
    let _ = Post::votes.gt(String::from("1"));
}

fn main() {}
