include!("support/models.rs");

#[allow(dead_code)]
async fn case(db: &Db) {
    let _ = Post::create(NewPost { body: Some("b".into()), votes: Some(1), published_at: None }).on(db).await;
}

fn main() {}
