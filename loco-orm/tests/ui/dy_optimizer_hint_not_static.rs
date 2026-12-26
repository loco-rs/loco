include!("support/models.rs");

fn hint_from_a_string(hint: String) {
    // A hint is part of the statement text, so it is a literal, never a run-time string.
    let _ = Post::query().optimizer_hints(&hint);
}

fn main() {}
