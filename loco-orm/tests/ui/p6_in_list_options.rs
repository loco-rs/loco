include!("support/models.rs");

#[allow(dead_code)]
fn case() {
    let _ = Post::title.in_list([Some("a"), None]);
}

fn main() {}
