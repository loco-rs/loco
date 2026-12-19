include!("support/models.rs");

#[allow(dead_code)]
async fn case(db: &Db) {
    let _ = Post::new().set(Post::user_id, Id::<User>::new(1)).set(Post::title, "t").create().on(&db.replica()).await;
}

fn main() {}
