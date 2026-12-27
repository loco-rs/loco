include!("support/models.rs");

#[allow(dead_code)]
fn case() {
    let _ = Post::query().order(User::name.desc());
}

fn main() {}
