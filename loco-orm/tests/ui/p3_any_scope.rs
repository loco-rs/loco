include!("support/models.rs");

#[allow(dead_code)]
fn case() {
    let _ = User::posts.any(User::email.eq("a"));
}

fn main() {}
