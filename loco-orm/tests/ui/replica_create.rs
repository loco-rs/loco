include!("support/models.rs");

#[allow(dead_code)]
async fn case(db: &Db) {
    let _ = Post::new().user_id(Id::<User>::new(1)).title("t").create(&db.replica()).await;
}

fn main() {}
