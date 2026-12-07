include!("support/models.rs");

// `with_deleted` exists only on a model with `#[soft_delete]`.
#[allow(dead_code)]
fn case() {
    let _ = Post::query().with_deleted();
}

fn main() {}
// probe-expects: E0599
