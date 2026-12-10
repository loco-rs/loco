include!("support/models.rs");

// Rails `where("title = ?", float)`: a string column is not compared with a float.
#[allow(dead_code)]
fn case() {
    let _ = Post::title.eq(0.0);
}

fn main() {}
