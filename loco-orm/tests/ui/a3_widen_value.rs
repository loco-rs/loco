include!("support/models.rs");

#[allow(dead_code)]
fn compare_with_a_double_value() {
    // Only an expression is widened; a `f64` value against an integer column is a type error.
    let _ = Post::filter(Post::votes.gt(1.5_f64));
}

fn main() {}
