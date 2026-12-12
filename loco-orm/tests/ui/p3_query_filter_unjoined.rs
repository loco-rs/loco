include!("support/models.rs");

#[allow(dead_code)]
fn case() {
    let _ = Post::query().filter(User::email.eq("a"));
}

fn main() {}
