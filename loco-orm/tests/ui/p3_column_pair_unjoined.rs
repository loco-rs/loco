include!("support/models.rs");

#[allow(dead_code)]
fn case() {
    let _ = Post::filter(Post::user_id.eq(User::id));
}

fn main() {}
