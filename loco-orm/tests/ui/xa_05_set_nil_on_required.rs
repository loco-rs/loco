include!("support/models.rs");

// Rails `title: nil` on a NOT NULL column.
#[allow(dead_code, unused_variables, unused_mut)]
async fn case(db: &Db) {
    let _ = Post::new().set(Post::title, None::<String>);
}

fn main() {}
