include!("support/models.rs");

#[allow(dead_code)]
async fn case<E: Executor>(db: &E) {
    let _ = Post::new().set(Post::user_id, Id::<User>::new(1)).set(Post::title, "t").create().on(db).await;
}

fn main() {}
