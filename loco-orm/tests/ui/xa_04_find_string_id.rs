include!("support/models.rs");

// Rails `find("1")`: the key is typed.
#[allow(dead_code, unused_variables, unused_mut)]
async fn case(db: &Db) {
    let _ = Post::find("1").on(db).await;
}

fn main() {}
