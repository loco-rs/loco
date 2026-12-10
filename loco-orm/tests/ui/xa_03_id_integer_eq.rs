include!("support/models.rs");

// Rails `where(id: 1)`: the key column is an `Id`, not an integer.
#[allow(dead_code, unused_variables, unused_mut)]
async fn case(db: &Db) {
    let _ = Post::id.eq(1);
}

fn main() {}
