include!("support/models.rs");

#[allow(dead_code)]
fn case() {
    let _ = Post::query().joins(User::posts);
}

fn main() {}
