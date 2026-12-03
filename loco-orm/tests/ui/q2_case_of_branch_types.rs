include!("support/models.rs");

#[allow(dead_code)]
fn branches() {
    let _ = case_of(Post::votes).when(1, "one").otherwise(0);
}

fn main() {}
