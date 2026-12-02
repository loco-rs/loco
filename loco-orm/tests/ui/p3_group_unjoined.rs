include!("support/models.rs");

#[allow(dead_code)]
fn case() {
    let _ = Post::query().group_by(User::id);
}

fn main() {}
