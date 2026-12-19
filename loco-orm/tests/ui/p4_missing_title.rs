include!("support/models.rs");

#[allow(dead_code)]
async fn case(db: &Db) {
    let _ = Post::create(NewPost { user_id: Id::<User>::new(1), body: None, votes: None, published_at: None }).on(db).await;
}

fn main() {}
