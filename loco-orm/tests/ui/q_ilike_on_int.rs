include!("support/models.rs");

#[allow(dead_code)]
fn case() {
    let _ = Post::votes.ilike("1%");
}

fn main() {}
