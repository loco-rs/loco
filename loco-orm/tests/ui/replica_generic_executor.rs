include!("support/models.rs");

#[allow(dead_code)]
async fn case<E: Executor>(db: &E) {
    let _ = Post::new().user_id(Id::<User>::new(1)).title("t").create(db).await;
}

fn main() {}
