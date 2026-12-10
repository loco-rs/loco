include!("support/models.rs");

// Rails `where("title = ?", bool)`: a string column is not compared with a bool.
#[allow(dead_code)]
fn case() {
    let _ = Post::title.eq(false);
}

fn main() {}
