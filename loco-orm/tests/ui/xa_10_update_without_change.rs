include!("support/models.rs");

// Rails `post.update(title: "x")`: changes go through `change()`.
#[allow(dead_code, unused_variables, unused_mut)]
async fn case(db: &Db) {
    let post = Post::find(1).on(db).await.unwrap();
    let _ = post.update(db).await;
}

fn main() {}
