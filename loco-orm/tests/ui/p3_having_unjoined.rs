include!("support/models.rs");

#[allow(dead_code)]
fn case() {
    let _ = Post::query().group_by(Post::user_id).having(User::name.eq("x"));
}

fn main() {}
