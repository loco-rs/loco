include!("support/models.rs");

// Rails `post.title = "x"; post.save`.
#[allow(dead_code, unused_variables, unused_mut)]
async fn case(db: &Db) {
    let mut post = Post::find(1).on(db).await.unwrap();
    post.title = "x".to_owned();
    let _ = post.save().on(db).await;
}

fn main() {}
