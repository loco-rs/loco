include!("support/models.rs");

// Rails `Post.create(title: "x")` without the required `user_id`.
#[allow(dead_code, unused_variables, unused_mut)]
async fn case(db: &Db) {
    let _ = Post::create(NewPost { title: "x".into(), body: None, votes: None, published_at: None }).on(db).await;
}

fn main() {}
