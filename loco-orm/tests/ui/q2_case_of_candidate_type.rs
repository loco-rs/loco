include!("support/models.rs");

#[allow(dead_code)]
fn candidates() {
    // The candidate is compared with the operand, so it has the operand's type.
    let _ = case_of(Post::title).when(1, "one").otherwise("other");
}

fn main() {}
